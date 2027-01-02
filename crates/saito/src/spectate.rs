//! Viewer-side ordering shared by replay-based Play and fixed-width GP/DoJa streams.
use saito_signaling::spectate::WatcherEvent;
use std::collections::VecDeque;
use web_time::{Duration, Instant};

/// PlayView's live indicator. Brief gaps between relay batches are normal.
pub(crate) fn live_state(
    reconnecting: bool,
    catching_up: bool,
    empty_since: Option<Instant>,
    now: Instant,
) -> i32 {
    if reconnecting {
        3
    } else if catching_up {
        1
    } else if empty_since
        .is_some_and(|t| now.saturating_duration_since(t) >= Duration::from_millis(600))
    {
        2
    } else {
        0
    }
}

#[cfg(any(gp_editor, pon))]
pub(crate) mod fixed;

/// Play drains after SetEnd. GP and DoJa can still receive a snapshot for the
/// playing set, so their reconnects must be allowed through while buffered.
#[derive(Clone, Copy)]
pub(crate) enum Tail {
    Empty,
    Ended,
    #[cfg(any(gp_editor, pon))]
    Playing(u32),
}

impl Tail {
    pub(crate) fn holds(self, event: &WatcherEvent) -> bool {
        let active: Option<u32> = match self {
            Self::Empty => return false,
            Self::Ended => None,
            #[cfg(any(gp_editor, pon))]
            Self::Playing(id) => Some(id),
        };
        match event {
            WatcherEvent::Closed(reason) => {
                matches!(reason.as_str(), "host-left" | "host-disconnected")
            }
            WatcherEvent::SetStart { set_id, .. } => Some(*set_id) != active,
            WatcherEvent::Snapshot { set: Some(s), .. } => Some(s.set_id) != active,
            _ => false,
        }
    }
}

#[derive(Default)]
pub(crate) struct WatchEvents {
    pending: VecDeque<WatcherEvent>,
    payload_bytes: usize,
}

// Allow two full relay room histories during a reconnect. Bound tiny events
// separately, including when playback is stuck waiting for a game pack.
const MAX_PAYLOAD: usize = 8 * 1024 * 1024;
const MAX_EVENTS: usize = 8192;

fn payload_bytes(event: &WatcherEvent) -> usize {
    match event {
        WatcherEvent::Snapshot { set: Some(set), .. } => {
            set.header_b64.len() + set.chunks.iter().map(|c| c.data_b64.len()).sum::<usize>()
        }
        WatcherEvent::SetStart { header_b64, .. } => header_b64.len(),
        WatcherEvent::Ticks { data_b64, .. } => data_b64.len(),
        _ => 0,
    }
}

impl WatchEvents {
    /// A rematch may follow the delayed final inputs in one network batch.
    /// Keep reading during playback so a subsequent disable cannot sit behind
    /// that rematch. Preserve wire order for all other gameplay messages.
    pub(crate) fn poll(
        &mut self,
        tail: Tail,
        mut read: impl FnMut() -> Result<Option<WatcherEvent>, saito_signaling::Error>,
    ) -> Result<Option<WatcherEvent>, saito_signaling::Error> {
        while let Some(event) = read()? {
            if let WatcherEvent::Closed(reason) = &event
                && reason == "disabled"
            {
                *self = Self::default();
                return Ok(Some(event));
            }
            if matches!(event, WatcherEvent::SetHistory { .. })
                || (self.pending.is_empty() && !tail.holds(&event))
            {
                return Ok(Some(event));
            }
            let size = payload_bytes(&event);
            if self.pending.len() >= MAX_EVENTS || size > MAX_PAYLOAD - self.payload_bytes {
                return Err(saito_signaling::Error {
                    kind: saito_signaling::ErrorKind::Broken,
                    detail: "spectator transition backlog exceeded".into(),
                });
            }
            self.payload_bytes += size;
            self.pending.push_back(event);
        }
        // Check the wire even on the frame the tail drains. Starting a
        // queued rematch would otherwise discard the prior replay buffer.
        if let Some(event) = self.pending.front()
            && !tail.holds(event)
        {
            self.payload_bytes -= payload_bytes(event);
            return Ok(self.pending.pop_front());
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use WatcherEvent::*;

    #[test]
    fn status_ignores_short_batch_gaps_and_prioritizes_reconnect() {
        let start = Instant::now();
        let now = start + Duration::from_millis(600);
        assert_eq!(
            live_state(false, false, Some(start), now - Duration::from_millis(1)),
            0
        );
        assert_eq!(live_state(false, false, Some(start), now), 2);
        assert_eq!(live_state(false, true, None, now), 1);
        assert_eq!(live_state(true, true, None, now), 3);
        assert_eq!(live_state(false, false, None, now), 0);
    }

    fn start(id: u32) -> WatcherEvent {
        SetStart {
            set_id: id,
            header_b64: String::new(),
        }
    }

    #[test]
    fn stalled_playback_cannot_queue_unlimited_events() {
        let mut queue = WatchEvents::default();
        assert!(queue.poll(Tail::Ended, || Ok(Some(start(2)))).is_err());
        assert_eq!(queue.pending.len(), MAX_EVENTS);
    }

    #[test]
    fn history_passes_a_held_rematch_but_ticks_stay_in_order() {
        let history = SetHistory {
            set_id: 1,
            header_b64: String::new(),
            chunks: vec![],
        };
        let ticks = Ticks {
            set_id: 2,
            from_tick: 0,
            count: 1,
            data_b64: "AA==".into(),
        };
        let mut wire = [
            start(2),
            ticks.clone(),
            history.clone(),
            Closed("host-left".into()),
        ]
        .into_iter();
        let mut queue = WatchEvents::default();
        let mut poll = |tail| queue.poll(tail, || Ok(wire.next())).unwrap();
        assert_eq!(poll(Tail::Ended), Some(history));
        assert_eq!(poll(Tail::Ended), None);
        assert_eq!(poll(Tail::Empty), Some(start(2)));
        assert_eq!(poll(Tail::Empty), Some(ticks));
        assert_eq!(poll(Tail::Ended), None);
        assert_eq!(poll(Tail::Empty), Some(Closed("host-left".into())));
        assert_eq!(poll(Tail::Empty), None);
        assert_eq!(queue.payload_bytes, 0);
    }

    #[test]
    fn last_frame_checks_for_history_and_disable_before_releasing_rematch() {
        let mut queue = WatchEvents::default();
        let mut wire = [start(2)].into_iter();
        assert_eq!(queue.poll(Tail::Ended, || Ok(wire.next())).unwrap(), None);
        let history = SetHistory {
            set_id: 1,
            header_b64: String::new(),
            chunks: vec![],
        };
        let disabled = Closed("disabled".into());
        let mut wire = [history.clone(), disabled.clone()].into_iter();
        let mut poll = || queue.poll(Tail::Empty, || Ok(wire.next())).unwrap();
        assert_eq!(poll(), Some(history));
        assert_eq!(poll(), Some(disabled));
        assert_eq!(poll(), None);
    }

    #[test]
    fn disable_overtakes_a_buffered_rematch() {
        let mut queue = WatchEvents::default();
        let mut wire = [start(2)].into_iter();
        assert_eq!(queue.poll(Tail::Ended, || Ok(wire.next())).unwrap(), None);
        let disabled = Closed("disabled".into());
        let mut wire = [disabled.clone()].into_iter();
        assert_eq!(
            queue.poll(Tail::Ended, || Ok(wire.next())).unwrap(),
            Some(disabled)
        );
        assert_eq!(queue.poll(Tail::Empty, || Ok(None)).unwrap(), None);
    }
}
