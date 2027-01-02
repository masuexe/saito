//! GP and DoJa encode a fixed number of bytes per confirmed tick. Play's
//! delta decoder and round checkpoints are deliberately outside this path.
use super::{Tail, WatchEvents};
use saito_signaling::spectate::{RoomSummary, SpectateWatcher, WatcherEvent, base64_decode};
use std::collections::VecDeque;
use web_time::{Duration, Instant};

pub(crate) enum WatchError {
    Signal(saito_signaling::Error),
    Closed(bool),
    Incompatible,
    Invalid,
}

pub(crate) trait Format {
    type Frame;
    type Setup;
    type Error: From<WatchError>;

    const HEADER_BYTES: usize;
    const FRAME_BYTES: usize;
    const MAX_BUFFERED: usize;
    const CATCHUP_THRESHOLD: usize;

    fn game_id(&self) -> &str;
    fn header(&self, bytes: &[u8]) -> Result<Self::Setup, Self::Error>;
    fn frame(bytes: &[u8]) -> Option<Self::Frame>;
}

pub(crate) struct Stream<F: Format> {
    pub set: u32,
    pub received: u32,
    pub frames: VecDeque<F::Frame>,
    pub finished: bool,
}

impl<F: Format> Default for Stream<F> {
    fn default() -> Self {
        Self {
            set: 0,
            received: 0,
            frames: VecDeque::new(),
            finished: false,
        }
    }
}

impl<F: Format> Stream<F> {
    pub(crate) fn catching_up(&self) -> bool {
        !self.finished && self.frames.len() > F::CATCHUP_THRESHOLD
    }

    pub(crate) fn tail(&self) -> Tail {
        if self.finished || self.frames.is_empty() {
            Tail::Empty
        } else {
            Tail::Playing(self.set)
        }
    }

    fn begin(&mut self, format: &F, set: u32, data: &str) -> Result<Option<F::Setup>, F::Error> {
        if set == 0 || data.len() > F::HEADER_BYTES.div_ceil(3) * 4 {
            return Err(WatchError::Incompatible.into());
        }
        let bytes = base64_decode(data).map_err(|_| WatchError::Invalid)?;
        let setup = format.header(&bytes)?;
        if set == self.set {
            return Ok(None);
        }
        *self = Self {
            set,
            ..Default::default()
        };
        Ok(Some(setup))
    }

    /// Both formats cap chunks at 4096 decoded bytes. Validate even an
    /// overlapping prefix, but charge only fresh ticks against the queue.
    pub fn append(&mut self, from: u32, count: u32, data: &str) -> Result<(), F::Error> {
        const MAX_BYTES: usize = 4096;
        if count == 0
            || count as usize > MAX_BYTES / F::FRAME_BYTES
            || data.len() > MAX_BYTES.div_ceil(3) * 4
            || from > self.received
        {
            return Err(WatchError::Invalid.into());
        }
        let end = from.checked_add(count).ok_or(WatchError::Invalid)?;
        let bytes = base64_decode(data).map_err(|_| WatchError::Invalid)?;
        let fresh = end.saturating_sub(self.received) as usize;
        if bytes.len() != count as usize * F::FRAME_BYTES
            || self.frames.len() + fresh > F::MAX_BUFFERED
        {
            return Err(WatchError::Invalid.into());
        }
        let before = self.frames.len();
        let skip = count as usize - fresh;
        for (i, row) in bytes.chunks_exact(F::FRAME_BYTES).enumerate() {
            let Some(frame) = F::frame(row) else {
                self.frames.truncate(before);
                return Err(WatchError::Invalid.into());
            };
            if i >= skip {
                self.frames.push_back(frame);
            }
        }
        self.received = self.received.max(end);
        Ok(())
    }
}

pub(crate) struct Watch<F: Format> {
    socket: SpectateWatcher,
    events: WatchEvents,
    empty_since: Option<Instant>,
    pub stream: Stream<F>,
    pub room: Option<RoomSummary>,
}

impl<F: Format> Watch<F> {
    pub fn connect(server: &str, code: &str) -> Result<Self, F::Error> {
        let peer = format!("watch-{:016x}", saito_rtc::random_u64());
        let socket = SpectateWatcher::connect(server, code, &peer, Duration::from_secs(30))
            .map_err(WatchError::Signal)?;
        Ok(Self {
            socket,
            events: WatchEvents::default(),
            empty_since: None,
            stream: Stream::default(),
            room: None,
        })
    }

    pub(crate) fn live_state(&self, now: Instant) -> i32 {
        super::live_state(
            self.is_reconnecting(),
            self.stream.catching_up(),
            self.empty_since,
            now,
        )
    }

    pub(crate) fn is_reconnecting(&self) -> bool {
        self.socket.is_reconnecting()
    }

    #[cfg(test)]
    pub(crate) fn force_reconnect(&mut self, now: Instant) {
        self.socket.force_reconnect(now);
    }

    #[cfg(pon)]
    pub fn close(&mut self) {
        self.socket.close();
    }

    fn update(&mut self, room: RoomSummary, format: &F) -> Result<(), F::Error> {
        if room.meta.game != format.game_id() {
            return Err(WatchError::Incompatible.into());
        }
        self.room = Some(room);
        Ok(())
    }

    /// Return a setup only on a new set. The resume cursor tracks contiguous
    /// received ticks, including the ones queued but not yet played.
    pub fn poll(&mut self, format: &F, now: Instant) -> Result<Option<F::Setup>, F::Error> {
        let mut setup = None;
        while let Some(event) = self
            .events
            .poll(self.stream.tail(), || self.socket.poll(now))
            .map_err(WatchError::Signal)?
        {
            match event {
                WatcherEvent::Snapshot { room, set } => {
                    self.update(room, format)?;
                    if let Some(s) = set {
                        if s.checkpoint.is_some() {
                            return Err(WatchError::Incompatible.into());
                        }
                        setup = self
                            .stream
                            .begin(format, s.set_id, &s.header_b64)?
                            .or(setup);
                        for c in s.chunks {
                            self.stream.append(c.from_tick, c.count, &c.data_b64)?;
                        }
                    }
                }
                WatcherEvent::RoomUpdate(room) => self.update(room, format)?,
                WatcherEvent::Spectators(count) => {
                    if let Some(r) = &mut self.room {
                        r.spectators = count;
                    }
                }
                WatcherEvent::SetStart { set_id, header_b64 } => {
                    setup = self.stream.begin(format, set_id, &header_b64)?.or(setup);
                }
                WatcherEvent::Ticks {
                    set_id,
                    from_tick,
                    count,
                    data_b64,
                } if set_id == self.stream.set && set_id != 0 => {
                    self.stream.append(from_tick, count, &data_b64)?;
                }
                WatcherEvent::Closed(reason) => {
                    return Err(WatchError::Closed(reason == "disabled").into());
                }
                _ => {}
            }
        }
        if setup.is_some() {
            self.empty_since = None;
        }
        if self.stream.set != 0 && self.stream.frames.is_empty() && !self.stream.finished {
            self.empty_since.get_or_insert(now);
        } else {
            self.empty_since = None;
        }
        self.socket.set_resume_cursor(
            (self.stream.set != 0).then_some((self.stream.set, self.stream.received)),
        );
        Ok(setup)
    }
}
