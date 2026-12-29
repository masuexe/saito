//! What two netplay peers say before a match, and how they agree it: the
//! lobby, the handshake and the loading, without any IO of their own; and
//! the same two players' way back to it after the match, for another. The
//! host brings the datagrams (the program's: a WebRTC data channel,
//! saito-rtc's link): [`Lobby::receive`] takes each one that arrives from
//! the other peer (every one, the match's frames too), [`Lobby::poll`] says
//! where things stand and [`Lobby::outgoing`] hands over what to send (the
//! match's frames too). A host runs that one loop from the moment its link
//! is open until it is dropped, whatever its screen shows: the lobby, the
//! loading, the match, its result. Nothing is assumed of delivery: a
//! datagram may be lost, reordered or come twice, and each side says its
//! part again every [`RESEND`] until the other has answered.
//!
//! **Nothing of a player's build crosses before the Reveal**: not its navi,
//! not its version, not a label of any kind; and a build's name never
//! crosses at all (a side is its facts, nothing more). What a peer says of
//! its player before the Reveal is their name and whether they are ready.
//!
//! Every datagram starts with a byte that says what it is ([`Kind`]): a
//! frame of a match's protocol (once it has started; item 5), or one of:
//!
//! 1. **Lobby** — the compatibility fields (the protocol's version, the
//!    engine's, the game, the content's hash, the background pool's
//!    identity, the role), so a peer that can't play the other's match says
//!    so at once; the match's settings ([`Settings`]: the game, the round
//!    wins its set is first to, each of its rounds' stage and background by
//!    name, stated or left to the seed, what a background left to the seed
//!    is drawn from, the ruleset, [`Settings::ruleset`], and whether the
//!    setups are open) with their stamp; whether the peer is ready to play
//!    them; its player's name ([`player_name`]: shown, never taken for who
//!    they are); and a clock to time the round trip by ([`Lobby::ping`]).
//!
//!    **The settings are the match's, and the host's alone** (the user:
//!    "only the host should be able to change rules"). The host changes
//!    them ([`Lobby::propose`]; a joiner's proposal changes nothing); the
//!    joiner adopts them, so both show the same, and both players' ready
//!    marks clear. A change carries a stamp one above the last, and the
//!    joiner adopts the host's settings wherever they are of a higher stamp
//!    than its own or differ from its own, as when it comes into the lobby.
//!    The host takes no settings from the joiner: what a joiner's lobby
//!    says of them is only whether it holds the host's yet. The settings
//!    are agreed when both players are ready on the same, of the same
//!    stamp.
//!
//!    **A build is checked under the settings' ruleset.** A build that
//!    holds what the ruleset doesn't allow (a chip, a navi, a patch card, a
//!    soul), or two versions' things under one version per build, can't be
//!    played; nothing is taken out of it (a ruleset that allows no patch
//!    cards refuses a build that holds any). A peer checks its own player's
//!    build so ([`Lobby::problems`], typed), again whenever the build or the
//!    settings change, and a player whose build can't be played as the
//!    settings stand can't be ready ([`Lobby::set_ready`]). The check is a
//!    build's (`saito_match::build::Checked::under`): the answer a build
//!    screen with the same ruleset has of the same side.
//! 2. **Hello** — once a peer sees the settings agreed: the compatibility
//!    fields, the lobby revisions it agrees to and the round wins the set
//!    is first to, in the clear, and one commitment: SHA-256 of the agreed settings' hash
//!    and the bytes of the Reveal it will send. A peer reveals nothing
//!    before it has the other's Hello.
//! 3. **Reveal** — the lobby revisions it is of (as its Hello said them),
//!    a peer's half of the seed (a nonce) and its side as the match will
//!    play it (its player's setup, in saito-match's binary, as it is).
//!    Each peer checks the other's side as it checks its own, and
//!    stops on one that breaks a rule ([`Reason::TheirBuild`] here,
//!    [`Reason::YourBuild`] there, each with the problems typed). A Reveal of other revisions is of an
//!    agreement that was taken back, come late: it is left. Each peer
//!    checks the other's Reveal against its commitment, and stops on one
//!    that doesn't match. The seed comes from both nonces; each round's
//!    place a round leaves is picked from it, alike on both peers
//!    (`Match::stated`).
//! 4. **Loading** — the match is agreed ([`Status::Loading`]), and each
//!    host loads what it will draw and play of it before its first tick
//!    (`crate::preload`: a `Preload` of the agreement's set, whose
//!    `fraction()` is what a host says here):
//!    each peer says how far its player's has got ([`Lobby::set_loading`],
//!    [`Lobby::set_loaded`]), which the other can show
//!    ([`Lobby::their_loading`]). The match starts ([`Status::Start`]) once
//!    this peer has loaded and has heard the other has: by its Loading, or
//!    by a frame of the match, which it sends only once it has started.
//!
//!    With it each peer says the digest of the match's first round at its
//!    start, as its own engine sets it up. Two programs that set the same
//!    agreed match up differently (engines of two builds, which the
//!    protocol's version should have told apart and didn't) would differ
//!    from the first tick: they stop here instead, before any tick, as
//!    programs of different versions ([`Reason::DifferentVersion`]).
//!
//!    One peer can take the match for agreed when the other doesn't: the
//!    other player took their ready back (or changed something) while the
//!    Reveals crossed, and its lobby went on to another revision before
//!    this peer's Reveal came. Such a peer isn't in that match. When this
//!    one hears its lobby again, it goes back to the lobby with it
//!    ([`Status::Pending`] after [`Status::Loading`]), its player not
//!    ready, and what its host had loaded is for nothing.
//!
//! 5. **The match, and after it** — a match's frames go between its
//!    player and the other peer through the lobby: the host takes the
//!    match's channel ([`Lobby::channel`], a `netplay::Channel` for a
//!    `NetPlayer`), the lobby hands the frames that come to it and puts the
//!    frames it sends among [`Lobby::outgoing`]'s ([`Status::Playing`]). A
//!    frame says which match it is of, by the match's seed
//!    ([`frame_datagram`]): one of a match that is over, come late, is
//!    nobody's.
//!
//!    When the match is over, or has stopped with the link still up, the
//!    host drops its player and the lobby goes on ([`Lobby::reopen`]): the
//!    same two players, the same settings, nobody ready, each free to bring
//!    another build; a new agreement is a new Hello and Reveal, with a new
//!    nonce, so another seed. The lobby's revisions go on counting from
//!    where they were, so what either peer said before the match, come
//!    late, is older than what it says now and is left. Each player comes
//!    back when their host says: one may be in the lobby while the other
//!    still looks at the result, whose peer says nothing of its lobby
//!    meanwhile, so its player is simply not ready yet
//!    ([`Lobby::their_reopened`] tells the one still in the match). A peer
//!    back in the lobby says the last frame its player sent again with its
//!    lobby's messages, until it hears the other's lobby: the other may
//!    still need it to end the match (the inputs it hadn't acknowledged, or
//!    the word that the player left the match).
//!
//! A **Refuse** ends it: the compatibility fields, a reason and, for a log,
//! the detail. The peer that refuses and the one that is refused each end
//! with a [`Failure`], whose [`Reason`] is what a host tells its player, in
//! its own words. A player who leaves says so the same way
//! ([`Lobby::leave`]), from the lobby, from a match or after one: that ends
//! both lobbies, and the link is the host's to drop. A peer answers a
//! Reveal or a Hello that comes again, after the match is agreed, with its
//! own Reveal ([`Agreement::answer`]).

mod settings_wire;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use web_time::Instant;

use saito_battle::content::{Content, ContentHash};
use saito_match::build::Checked;
use saito_match::check::Problem;
use saito_match::ruleset::{Ruleset, Rulesets};
use saito_match::{BackgroundPick, Match, RoundSettings, Set, Side};
use saito_netplay::protocol;
use saito_netplay::rng::SplitMix64;
use saito_netplay::wire::{Reader, Writer};
use sha2::{Digest, Sha256};

use crate::connection::{Ping, Reconnecting};
use crate::netplay::Channel;

/// How often a peer says its part again until the other answers.
pub const RESEND: Duration = Duration::from_millis(100);

/// What a datagram is: its first byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// A frame of a match's protocol (`saito_netplay::protocol::Frame`),
    /// after the seed of the match it is of ([`frame_datagram`]).
    Frame = 0,
    Lobby = 1,
    Hello = 2,
    Reveal = 3,
    /// Why a peer won't play: its compatibility fields, a reason, and the
    /// detail as UTF-8 text.
    Refuse = 4,
    /// How far a peer is with loading the agreed match.
    Loading = 5,
    /// EXE6 Random Battle pre-battle prep (ready state and Regular/Tag chip marks).
    RandomPrep = 6,
}

impl Kind {
    pub fn of(byte: u8) -> Option<Kind> {
        [Kind::Frame, Kind::Lobby, Kind::Hello, Kind::Reveal, Kind::Refuse, Kind::Loading, Kind::RandomPrep].into_iter().find(|k| *k as u8 == byte)
    }
}

/// Which side a peer plays: the host is side 0, the joiner side 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Host,
    Join,
}

impl Role {
    /// The side of the battle this role's player plays.
    pub fn side(self) -> usize {
        match self {
            Role::Host => 0,
            Role::Join => 1,
        }
    }
}

/// A match's frame as the link carries it: its kind, the seed of the match
/// it is of (four bytes, the least first), then the frame. The seed tells
/// one match's frames from another's on the same link: the two players of
/// a match play another without a new link ([`Lobby::reopen`]), and a frame
/// of the one before, come late, is none of the next one's.
pub fn frame_datagram(seed: u32, frame: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(5 + frame.len());
    out.push(Kind::Frame as u8);
    out.extend_from_slice(&seed.to_le_bytes());
    out.extend_from_slice(frame);
    out
}

/// The frame `datagram` carries, if it is a frame of the match of `seed`
/// ([`frame_datagram`]).
pub fn match_frame(seed: u32, datagram: &[u8]) -> Option<&[u8]> {
    let (&kind, body) = datagram.split_first()?;
    let (of, frame) = body.split_first_chunk::<4>()?;
    (kind == Kind::Frame as u8 && u32::from_le_bytes(*of) == seed).then_some(frame)
}

/// saito's version (the workspace's, or `$SAITO_VERSION` for Canary builds).
pub const ENGINE: &str = match option_env!("SAITO_VERSION") {
    Some(v) if !v.is_empty() => v,
    _ => env!("CARGO_PKG_VERSION"),
};

/// Whether `version` carries a `-canary` pre-release identifier (e.g. `"0.19.0-canary.42"`).
pub fn is_canary_version(version: &str) -> bool {
    version
        .split_once('-')
        .is_some_and(|(_, pre)| pre.split('.').next().is_some_and(|tag| tag.eq_ignore_ascii_case("canary")))
}

/// The part of a saito version two peers must share to play
/// ([`saito_replay::line`]: its major and minor numbers). A patch release
/// keeps netplay with the others of its minor version; a minor release
/// breaks it. Canary builds (`-canary` pre-release) are isolated onto their
/// own `<major>.<minor>-canary` netplay line so experimental simulation changes
/// never desync against stable peers. The first round's digest at loading still
/// stops two programs that would set a match up differently.
pub fn netplay_line(version: &str) -> std::borrow::Cow<'_, str> {
    let base = saito_replay::line(version);
    if is_canary_version(version) {
        std::borrow::Cow::Owned(format!("{base}-canary"))
    } else {
        std::borrow::Cow::Borrowed(base)
    }
}

/// Why a lobby ended without a match, as a host can tell its player: each
/// reason in the host's own words (a catalog's string, in the player's
/// language). A [`Failure`]'s detail is never shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The two programs differ: another netplay protocol, another engine,
    /// or engines that set the agreed match up differently. Both players
    /// need the same version of the program.
    DifferentVersion,
    /// The other player's match is of another game: `theirs`, by its id.
    DifferentGame { theirs: String },
    /// The same game, but other content: the two players' packs differ.
    DifferentContent,
    /// This player's build breaks a rule of the game as the match would
    /// play it, by the other side's checks, which refused it. `problems`
    /// is what this peer's own check says of it, typed, for a host to word
    /// (none where this peer finds nothing wrong: the two programs differ).
    YourBuild { problems: Vec<Problem> },
    /// The other player's build breaks a rule of the game as the match
    /// would play it: `problems` is what, typed.
    TheirBuild { problems: Vec<Problem> },
    /// The other player left the lobby.
    OpponentLeft,
    /// This player left the lobby ([`Lobby::leave`]).
    Left,
    /// Nothing came from the other side for the lobby's timeout.
    NoAnswer,
    /// The other side didn't keep the handshake: it revealed something
    /// other than it committed to, said what doesn't read, or plays the
    /// same role (or it says this side did). Nothing a player can mend.
    Protocol,
}

/// A lobby that ended without a match: the reason, which is what the player
/// is told (in the host's words), and the detail, in English, for a log
/// only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub reason: Reason,
    pub detail: String,
}

/// A refusal's reason as the wire carries it: what the peer that refuses
/// found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Refusal {
    /// Another protocol or engine.
    Version = 1,
    /// Another game.
    Game = 2,
    /// The same game, other content.
    Content = 3,
    /// The handshake wasn't kept (the same role, a Reveal that doesn't
    /// match its commitment, a message that doesn't read).
    Protocol = 4,
    /// The other's build breaks a rule.
    Build = 5,
    /// The player left the lobby.
    Left = 6,
}

impl Refusal {
    fn of(byte: u8) -> Option<Refusal> {
        [Refusal::Version, Refusal::Game, Refusal::Content, Refusal::Protocol, Refusal::Build, Refusal::Left].into_iter().find(|r| *r as u8 == byte)
    }

    /// The refusal of what this peer found (`reason`, a local one).
    fn saying(reason: &Reason) -> Refusal {
        match reason {
            Reason::DifferentVersion => Refusal::Version,
            Reason::DifferentGame { .. } => Refusal::Game,
            Reason::DifferentContent => Refusal::Content,
            Reason::TheirBuild { .. } => Refusal::Build,
            Reason::Left => Refusal::Left,
            Reason::YourBuild { .. } | Reason::OpponentLeft | Reason::NoAnswer | Reason::Protocol => Refusal::Protocol,
        }
    }

    /// What the peer that is refused tells its player: `theirs` is the
    /// refusing peer's, and `problems` what this peer's own check says of
    /// its player's build.
    fn heard(self, theirs: &Compat, problems: &[Problem]) -> Reason {
        match self {
            Refusal::Version => Reason::DifferentVersion,
            Refusal::Game => Reason::DifferentGame { theirs: theirs.game.clone() },
            Refusal::Content => Reason::DifferentContent,
            Refusal::Protocol => Reason::Protocol,
            Refusal::Build => Reason::YourBuild { problems: problems.to_vec() },
            Refusal::Left => Reason::OpponentLeft,
        }
    }
}

/// What two peers must share to play together: the protocol's version, the
/// engine's (the state's digest covers its layout, and the simulation must
/// be the same code), the game (a match is of one), the content (its hash)
/// and the background pool (its identity: every game's backgrounds, which a
/// round may be drawn on and the seed picks from, and which the content's
/// hash leaves out, `Content::background_pool`); and opposite roles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compat {
    pub protocol: u16,
    pub engine: String,
    pub game: String,
    pub content: ContentHash,
    pub backgrounds: u64,
    pub role: Role,
}

impl Compat {
    /// This build's, on `content`, in `role`.
    pub fn new(content: &Content, role: Role) -> Compat {
        Compat {
            protocol: protocol::VERSION,
            engine: ENGINE.to_string(),
            game: content.game().to_string(),
            content: content.hash(),
            backgrounds: content.background_pool.identity(),
            role,
        }
    }

    fn write(&self, w: &mut Writer) {
        w.put(&self.protocol);
        w.put(&self.engine);
        w.put(&self.game);
        w.put(&self.content);
        w.put(&self.backgrounds);
        w.put(&(self.role == Role::Join));
    }

    /// A peer's fields from the start of one of its datagrams. The
    /// protocol's version comes first, and nothing after it is read of a
    /// peer of another (its datagrams may be laid out another way): such a
    /// peer has that version and nothing else known of it.
    fn read(&self, r: &mut Reader) -> std::io::Result<Compat> {
        let protocol: u16 = r.get()?;
        if protocol != self.protocol {
            return Ok(Compat { protocol, engine: String::new(), game: String::new(), content: ContentHash(0), backgrounds: 0, role: self.role });
        }
        Ok(Compat {
            protocol,
            engine: r.get()?,
            game: r.get()?,
            content: r.get()?,
            backgrounds: r.get()?,
            role: if r.get::<bool>()? { Role::Join } else { Role::Host },
        })
    }

    /// Why this peer can't play with `other`, if it can't.
    pub fn mismatch(&self, other: &Compat) -> Option<Failure> {
        let failure = |reason, detail| Some(Failure { reason, detail });
        if other.protocol != self.protocol {
            return failure(Reason::DifferentVersion, format!("the other side speaks netplay protocol {}, this one {}", other.protocol, self.protocol));
        }
        if netplay_line(&other.engine) != netplay_line(&self.engine) {
            return failure(
                Reason::DifferentVersion,
                format!("the other side runs saito {}, this one {}: both must run {}.x", other.engine, self.engine, netplay_line(&self.engine)),
            );
        }
        if other.game != self.game {
            return failure(Reason::DifferentGame { theirs: other.game.clone() }, format!("the other side plays {}, this one {}: a match is of one game", other.game, self.game));
        }
        if other.content != self.content {
            return failure(
                Reason::DifferentContent,
                format!("the other side plays other content (its hash {}, this one's {}): both must play the same content", other.content, self.content),
            );
        }
        if other.backgrounds != self.backgrounds {
            return failure(
                Reason::DifferentContent,
                format!(
                    "the other side has other backgrounds (its pool {:016x}, this one's {:016x}): both must play the same content",
                    other.backgrounds, self.backgrounds
                ),
            );
        }
        if other.role == self.role {
            let what = if self.role == Role::Host { "host" } else { "join" };
            return failure(Reason::Protocol, format!("both sides {what}: one hosts and the other joins"));
        }
        None
    }
}

/// What a match is played as, that both peers agree: its game (a match is
/// of one), the round wins its set is first to and each of its rounds'
/// stage and background stated or left to the seed, what a background left
/// to the seed is drawn from, the ruleset it is played under (which builds
/// may play it), whether the setups are open, and the custom screen's
/// time limit.
/// They are the match's, the host's alone: both see the same, and a change
/// clears both ready marks ([`Lobby::propose`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub game: String,
    /// The rounds the set may take: `2n − 1` for a set first to `n` round
    /// wins (`saito_match::rounds_for`, `n` from 1 to
    /// [`saito_match::MAX_FIRST_TO`]): one is a single battle (first to 1),
    /// three the original's triple battle (first to 2).
    pub rounds: Vec<RoundSettings>,
    /// What a round's background left to the seed is drawn from: as the
    /// game picks a link battle's (`BackgroundPick::Game`, a match's own
    /// way), or the background pool, every game's (`Pool`: Practice's) or
    /// the match's game's alone (`GamePool`: saito's Play).
    pub backgrounds: BackgroundPick,
    /// The ruleset (`saito_match::ruleset`): what each build may hold, so
    /// each is checked under it ([`Settings::checked`]) and one that holds
    /// what it doesn't allow can't be played (nothing is taken out of a
    /// build: a ruleset that allows no patch cards refuses a build with
    /// any), and whether each build must be one version's
    /// ([`Lobby::set_ruleset`]).
    pub ruleset: Ruleset,
    /// The players see each other's setups during the match: a host may
    /// show each player both builds, where without it each sees their own
    /// only. (It is the host's to honor: each peer has the other's side
    /// from the Reveal on, as the simulation needs it.) Beside the ruleset,
    /// not of it (the user: "i think closed setup should not be part of the
    /// ruleset actually"), and off in a new lobby (the user: "closed setups
    /// should be open setups instead and it should be off by default").
    pub open_setups: bool,
    /// The custom screen's time limit in seconds, one of
    /// `saito_match::CUSTOM_SCREEN_TIMES`, or none: no limit, as in the
    /// original (`Match::custom_screen_time`). saito's own: a player's screen
    /// closes as if OK were pressed when their time is up, the chips picked so
    /// far their hand (docs/engine/custom-screen.md §6.1). A new lobby's is
    /// 60 seconds (`saito_match::DEFAULT_CUSTOM_SCREEN_TIME`).
    pub custom_screen_time: Option<u16>,
    /// Official EXE6 Random Battle rank (`Some(Rank1 | Rank2 | Rank3)`), or `None` for normal builds.
    pub random_battle: Option<saito_match::RandomRank>,
    /// Dark Soul AI (Auto Battle Data) rule mode for EXE4 / EXE5 (`Original`, `LegacyCollection`, or `DoubleTeamDs`).
    pub abd_mode: saito_match::AbdMode,
    /// Per-round hard cap on repeated uses of the same Mega / Giga / Dark / PA chip by ABD
    /// (`None` = unlimited, `Some(1..=15)` = max uses per round, default when enabled is 5).
    pub abd_chip_cap: Option<u8>,
    /// Per-effect ChargeShot Addition probability fix bitmask for EXE5 / EXE6.
    pub cs_prob_fix: saito_match::CsProbFix,
    /// EXE4 Legacy Collection rule: disable the All Guard patch card effect.
    pub all_guard_disabled: bool,
    /// EXE5 Legacy Collection rule: consume a refused dimming dark chip cut-in after one trigger.
    pub dark_cut_in_fix: bool,
    /// EXE6 Legacy Collection rule: extend ElcPuls2 hold time from 5 to 60 ticks (`false` = Original GBA).
    pub elcpuls2_lc: bool,
    /// EXE1/EXE2 screen-dimming Cut-In rule (`false` = Original without Cut-In, `true` = Cut-In enabled).
    pub cut_in_enabled: bool,
    /// EXE2 Prism splash mercy-flashing rule (`false` = Original GBA no flash, `true` = Legacy Collection PvP flashing).
    pub prism_flash: bool,
    /// EXE2 Balloon 999 rule (`false` = Off, `true` = SonicBoom lingers on AquaBall/ElecBall/HeatBall only to stack 999).
    pub balloon_999: bool,
    /// EXE4.5 Real Operation Auto Charge rule (`false` = Original, `true` = attack charge commands stay active until toggled off).
    pub real_op_auto_charge: bool,
    /// EXE3 screen-dimming counter rule (`TimingGuard` = Original EXE3, `CutIn` = Cut-In only, `Both` = Timing Guard + Cut-In).
    pub dimming_counter: saito_match::DimmingCounterMode,
    /// EXE3 NetBattle stage weight-class pool (`TriBattle` / `Light` / `Middle` / `Heavy` / `All`).
    pub stage_weight_class: saito_match::StageWeightClass,
    /// EXE5 outdoor sunlight state (`true` = Outdoor/Sunny default, `false` = Indoor/Shade).
    pub sun_enabled: bool,
    /// EXE5DS rule: force any Shout trigger (mic or quick-shout) to Tier 3 / Full Synchro.
    pub ds_shout_max_only: bool,
    /// EXE4 tournament hologram-grid battle intro mode (`Off` / `Auto` / `On`).
    pub tournament_intro: saito_battle::setup::TournamentIntroMode,
    /// Whether Modern Mode (built-in 5-tick command presets) is allowed in this lobby.
    /// Always defaults to `false` (Classic Only) on every new lobby.
    pub modern_mode: bool,
}

impl Settings {
    /// A match of `game` whose set is first to `wins` round wins (1 to
    /// [`saito_match::MAX_FIRST_TO`]), every place left to the seed as the
    /// game picks a link battle's, under `ruleset` (a new lobby's: the
    /// game's first preset, `Rulesets::first`, or the one the player plays
    /// by), with setups not open and the custom screen's time limit 60
    /// seconds.
    pub fn new(game: &str, wins: u8, ruleset: Ruleset) -> Settings {
        Settings {
            game: game.to_string(),
            rounds: rounds_of(wins),
            backgrounds: BackgroundPick::Game,
            ruleset,
            open_setups: false,
            custom_screen_time: Some(saito_match::DEFAULT_CUSTOM_SCREEN_TIME),
            random_battle: None,
            abd_mode: saito_match::AbdMode::default_for(game),
            abd_chip_cap: None,
            cs_prob_fix: saito_match::CsProbFix::NONE,
            all_guard_disabled: false,
            dark_cut_in_fix: false,
            elcpuls2_lc: false,
            cut_in_enabled: false,
            prism_flash: false,
            balloon_999: false,
            real_op_auto_charge: false,
            dimming_counter: saito_match::DimmingCounterMode::TimingGuard,
            stage_weight_class: saito_match::StageWeightClass::TriBattle,
            sun_enabled: true,
            ds_shout_max_only: false,
            tournament_intro: saito_battle::setup::TournamentIntroMode::Off,
            modern_mode: false,
        }
    }

    /// The round wins the set is first to.
    pub fn first_to(&self) -> u8 {
        saito_match::first_to(self.rounds.len()).expect("the settings' rounds are a set's")
    }

    /// A set first to `wins` round wins (1 to [`saito_match::MAX_FIRST_TO`];
    /// each place left to the seed).
    pub fn set_first_to(&mut self, wins: u8) {
        self.rounds = rounds_of(wins);
    }

    /// A match file's: its game, its rounds, what their backgrounds are
    /// drawn from and its custom screen's time limit (none where it states
    /// none), under `ruleset`, with setups not open.
    pub fn of_match(m: &Match, ruleset: Ruleset) -> Settings {
        Settings {
            game: m.game.clone(),
            rounds: m.rounds.clone(),
            backgrounds: m.backgrounds,
            ruleset,
            open_setups: false,
            custom_screen_time: m.custom_screen_time,
            random_battle: m.random_battle,
            abd_mode: m.abd_mode,
            abd_chip_cap: m.abd_chip_cap,
            cs_prob_fix: m.cs_prob_fix,
            all_guard_disabled: m.all_guard_disabled,
            dark_cut_in_fix: m.dark_cut_in_fix,
            elcpuls2_lc: m.elcpuls2_lc,
            cut_in_enabled: m.cut_in_enabled,
            prism_flash: m.prism_flash,
            balloon_999: m.balloon_999,
            real_op_auto_charge: m.real_op_auto_charge.iter().any(|&v| v),
            dimming_counter: m.dimming_counter,
            stage_weight_class: m.stage_weight_class,
            sun_enabled: m.sun_enabled,
            ds_shout_max_only: m.ds_shout_max_only,
            tournament_intro: m.tournament_intro,
            modern_mode: false,
        }
    }

    /// `side` checked as a build under these settings' ruleset: a build's
    /// check (`saito_match::build::Checked::under`, the one a build screen
    /// with the same ruleset asks), whose `problems` are what is wrong,
    /// typed (none: the build can be played in this match). The side is
    /// played as it is.
    pub fn checked(&self, content: &Arc<Content>, rulesets: &Rulesets, side: &Side) -> Checked {
        Checked::under(content, &self.game, side, rulesets, &self.ruleset)
    }
}

/// The rounds of a set first to `wins` round wins (clamped to 1 to
/// [`saito_match::MAX_FIRST_TO`]), each place left to the seed.
fn rounds_of(wins: u8) -> Vec<RoundSettings> {
    vec![RoundSettings::default(); saito_match::rounds_for(wins.clamp(1, saito_match::MAX_FIRST_TO))]
}

/// The match both peers agreed: the settings (its rounds and its ruleset),
/// the seed (from both peers' nonces), both sides (by side: the host's,
/// then the joiner's), this
/// peer's side, the set they play and its match (every round's place stated, as the seed picks those
/// the settings leave: what a replay keeps); both players' names as their
/// lobbies said them last (by side); and this peer's Reveal as sent, which
/// it sends again to a Hello or a Reveal that comes after the match is
/// agreed.
#[derive(Clone)]
pub struct Agreement {
    pub settings: Settings,
    pub seed: u32,
    pub sides: [Side; 2],
    pub side: usize,
    pub set: Set,
    pub m: Match,
    pub names: [String; 2],
    pub answer: Vec<u8>,
    /// Final Random Battle prep datagram, resent if the peer still asks during prep.
    pub prep_answer: Option<Vec<u8>>,
    /// Per-side Modern Mode active flag (`[side0, side1]`), always `[false, false]` when `settings.modern_mode` is false.
    pub modern_players: [bool; 2],
}

/// Snapshot of the EXE6 Random Battle pre-battle prep phase (stats confirmation, 30-chip folder
/// inspection, and per-player 30 MB Regular / 60 MB Tag selection).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RandomPrepState {
    pub rank: saito_match::RandomRank,
    pub seed: u32,
    pub folder: saito_match::Folder,
    pub my_marks: saito_match::random_battle::RandomMarks,
    pub my_ready: bool,
    pub their_ready: bool,
}

impl Agreement {
    /// Whether the players agreed to see each other's setups: without it the
    /// host shows this player their own build only (`sides[side]`), during
    /// the match and wherever the match is shown again (a recording that is
    /// to honor it must keep it).
    pub fn open_setups(&self) -> bool {
        self.settings.open_setups
    }
}

/// How a lobby stands after a poll.
pub enum Status<'a> {
    /// Still agreeing: poll it again.
    Pending,
    /// EXE6 Random Battle pre-battle prep: both players inspect the shared 30-chip folder & rank
    /// stats and pick their own Regular (30 MB) and Tag (60 MB) chips before loading starts.
    RandomPrep(RandomPrepState),
    /// The match is agreed and both sides are revealed: the host loads what
    /// it needs of it, saying how far it is ([`Lobby::set_loading`]) and
    /// when it is done ([`Lobby::set_loaded`]), and polls on. (The next
    /// poll may say `Pending` again: the other player took their ready back
    /// as the match was agreed, and both are back in the lobby.)
    Loading(&'a Agreement),
    /// Both players have loaded: the match starts now. The host takes the
    /// match's channel ([`Lobby::channel`]) and makes a `NetPlayer` of the
    /// agreement's set on it; until it has, every poll says this.
    Start(&'a Agreement),
    /// The match's channel is out: the match is being played, or is over
    /// with its result still shown. The host goes on feeding and polling
    /// the lobby (it carries the match's frames), and when the match is
    /// over, or has stopped with the link still up, drops the player and
    /// calls [`Lobby::reopen`] for the lobby again.
    Playing,
    /// No match (or no more of them), and why.
    Failed(&'a Failure),
}

/// A match's frames between the lobby and the channel it gave the match's
/// player.
#[derive(Default)]
struct Wire {
    /// The frames that came, for the player.
    incoming: VecDeque<Vec<u8>>,
    /// The frames the player sent, as the link carries them, for the
    /// lobby's host to send.
    outgoing: Vec<Vec<u8>>,
    /// The latest frame the player sent, as the link carries it.
    last: Option<Vec<u8>>,
    /// The link is down and being made again, as the host says.
    down: Option<Reconnecting>,
}

/// The most frames kept for a player or a host that isn't taking them: the
/// newest (a frame carries everything the ones before it did that isn't
/// acknowledged).
const MOST_FRAMES: usize = 64;

fn lock(wire: &Mutex<Wire>) -> MutexGuard<'_, Wire> {
    wire.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Add `frame` to `frames`, the oldest going when there are too many.
fn keep(frames: &mut VecDeque<Vec<u8>>, frame: Vec<u8>) {
    if frames.len() >= MOST_FRAMES {
        frames.pop_front();
    }
    frames.push_back(frame);
}

/// The channel of a match a lobby started ([`Lobby::channel`]), for its
/// `NetPlayer`: the frames the lobby was given of this match
/// ([`Lobby::receive`]), and the player's own to the lobby's
/// [`Lobby::outgoing`]. It has no error of its own: the link's are its
/// host's to see, which holds the link. Once the lobby has gone on
/// ([`Lobby::reopen`]) or is gone, nothing comes on it and what is sent on
/// it goes nowhere.
pub struct MatchChannel {
    wire: Arc<Mutex<Wire>>,
    seed: u32,
    taken: Vec<u8>,
}

impl Channel for MatchChannel {
    fn send(&mut self, frame: &[u8]) -> Result<(), String> {
        // (The lobby has let go of the match: nobody takes them.)
        if Arc::strong_count(&self.wire) == 1 {
            return Ok(());
        }
        let datagram = frame_datagram(self.seed, frame);
        let mut wire = lock(&self.wire);
        wire.last = Some(datagram.clone());
        if wire.outgoing.len() >= MOST_FRAMES {
            wire.outgoing.remove(0);
        }
        wire.outgoing.push(datagram);
        Ok(())
    }

    fn recv(&mut self) -> Result<Option<&[u8]>, String> {
        let Some(frame) = lock(&self.wire).incoming.pop_front() else { return Ok(None) };
        self.taken = frame;
        Ok(Some(&self.taken))
    }

    fn reconnecting(&self) -> Option<Reconnecting> {
        lock(&self.wire).down
    }

    /// (The players stay together: the lobby goes on.)
    fn outlives_match(&self) -> bool {
        true
    }
}

/// The other peer's latest lobby state: its revision, the settings it holds
/// and their stamp, whether it is ready, its player's name.
#[derive(Clone, Debug)]
struct Theirs {
    revision: u32,
    stamp: u32,
    settings: Settings,
    ready: bool,
    name: String,
    modern_active: bool,
    auto_charge_active: bool,
}

/// The most characters of a player's name the lobby carries.
pub const NAME_LENGTH: usize = 16;

/// A player's name as the lobby carries and shows it: its control
/// characters left out, trimmed, at most [`NAME_LENGTH`] characters. A
/// name is only shown: nothing takes it for who the player is.
pub fn player_name(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(NAME_LENGTH).collect::<String>().trim_end().to_string()
}

/// Where the handshake is past the lobby.
enum Phase {
    Lobby,
    /// The settings are agreed: this peer's Hello and Reveal are made and
    /// its Hello is out; the other's Hello hasn't come.
    Hello(Committed),
    /// The other's Hello has come: this peer's Reveal is out.
    Reveal(Committed, [u8; 32]),
    /// EXE6 Random Battle pre-battle prep: seed & shared 30-chip folder are agreed, both players
    /// inspect stats/folder and pick their own Regular (30 MB) & Tag (60 MB) chips before loading.
    RandomPrep(Box<RandomPrep>),
    /// The match is agreed: loading, then started.
    Done(Box<Agreement>),
    Failed(Failure),
}

struct RandomPrep {
    settings: Settings,
    rank: saito_match::RandomRank,
    seed: u32,
    folder: saito_match::Folder,
    me: usize,
    names: [String; 2],
    answer: Vec<u8>,
    agreed_with: u32,
    my_marks: saito_match::random_battle::RandomMarks,
    my_ready: bool,
    their_ready: bool,
    their_marks: saito_match::random_battle::RandomMarks,
    modern_players: [bool; 2],
}

impl RandomPrep {
    fn state(&self) -> RandomPrepState {
        RandomPrepState {
            rank: self.rank,
            seed: self.seed,
            folder: self.folder.clone(),
            my_marks: self.my_marks,
            my_ready: self.my_ready,
            their_ready: self.their_ready,
        }
    }

    fn datagram(&self) -> Vec<u8> {
        let mut out = vec![Kind::RandomPrep as u8];
        let mut w = Writer(&mut out);
        w.put(&self.seed);
        w.put(&self.my_ready);
        // Only reveal our Regular/Tag picks once we confirm ready.
        let (reg, ta, tb) = if self.my_ready {
            (
                self.my_marks.regular.unwrap_or(0xFF),
                self.my_marks.tags.map_or(0xFF, |(a, _)| a),
                self.my_marks.tags.map_or(0xFF, |(_, b)| b),
            )
        } else {
            (0xFF, 0xFF, 0xFF)
        };
        w.put(&reg);
        w.put(&ta);
        w.put(&tb);
        out
    }
}

/// What a peer committed to: the settings (and their hash), the revisions
/// agreed (this peer's, the other's), its Hello and its Reveal as sent.
#[derive(Clone)]
struct Committed {
    settings: Settings,
    hash: [u8; 32],
    revisions: (u32, u32),
    hello: Vec<u8>,
    reveal: Vec<u8>,
}

/// How far a peer's loading is, as the wire carries it: 255 parts.
const LOADING_PARTS: f32 = 255.0;

/// One peer's lobby and handshake.
pub struct Lobby {
    content: Arc<Content>,
    /// The game's rulesets: what the settings' ruleset is read and checked
    /// by.
    rulesets: Arc<Rulesets>,
    compat: Compat,
    /// The match's settings as this peer holds them, and their stamp.
    mine: Settings,
    stamp: u32,
    ready: bool,
    my_modern: bool,
    my_auto_charge: bool,
    /// This player's name ([`player_name`]).
    name: String,
    revision: u32,
    theirs: Option<Theirs>,
    side: Side,
    /// What is wrong with this player's build as the settings would play
    /// it, typed: checked again whenever the side or the settings change.
    problems: Vec<Problem>,
    /// The nonces this peer draws from (a fresh one each time it reveals).
    nonces: Nonces,
    nonce: u64,
    phase: Phase,
    /// A Hello or a Reveal of the other's that came before this peer could
    /// take it (by its revisions, or a Reveal before its Hello).
    their_hello: Option<((u32, u32), u8, [u8; 32])>,
    their_reveal: Option<Vec<u8>>,
    /// Loading the agreed match: the digest of its first round at its
    /// start, as this engine sets it up; how far this peer is (of
    /// [`LOADING_PARTS`]) and whether it is done; the other's, with the
    /// seed of the match it is loading and its start's digest; and whether
    /// the other has started (a frame of the match came).
    start_digest: u64,
    loading: (u8, bool),
    their_loading: Option<(u32, u64, u8, bool)>,
    their_frame: bool,
    started: bool,
    /// The other peer's lobby revision the agreed match is of.
    agreed_with: u32,
    /// The match's frames, to and from its channel; whether the channel was
    /// taken (the match is being played); and whether the other peer was
    /// heard back in its lobby while this one's match was still up.
    wire: Arc<Mutex<Wire>>,
    playing: bool,
    their_reopened: bool,
    /// After a match: the last frame its player sent, said again with the
    /// lobby's messages until the other peer is heard in its lobby.
    tail: Option<Vec<u8>>,
    /// The round trip, timed by the lobby's own messages: the other's
    /// clock as its latest message said it, and when that came; and the
    /// ping so far.
    their_clock: Option<(u32, Instant)>,
    ping: Option<Ping>,
    outgoing: Vec<Vec<u8>>,
    /// The lobby state changed: say it now.
    changed: bool,
    sent: Option<Instant>,
    start: Option<Instant>,
    heard: Option<Instant>,
    timeout: Duration,
    /// A peer whose content's hash isn't this one's (all else the same) is waited on rather than refused, its
    /// hash told the host ([`Lobby::their_content`]); and so is one whose background pool isn't this one's, its
    /// pool told ([`Lobby::their_backgrounds`]): set by a host that can find content by its hash and take every
    /// game's newest ([`Lobby::wait_on_content`]).
    waits_on_content: bool,
    their_content: Option<ContentHash>,
    their_backgrounds: Option<u64>,
    /// The other's pool this host last took every game's newest content against, and what it couldn't have then
    /// ([`Lobby::updated_backgrounds`]).
    updated_against: Option<(u64, Option<String>)>,
}

impl Lobby {
    /// A peer's lobby in `role` on `content`, holding `settings` (not ready
    /// yet) with this player's `side`, its nonces drawn from `entropy` (the
    /// system's randomness in play: [`Nonces`] says why it must be secret); it
    /// fails if nothing comes from the other peer for `timeout`. (A joiner's
    /// settings last until it hears the host's, which it adopts.) A host
    /// makes it once its link to the other player is open, with a timeout
    /// longer than its link takes to give a dropped connection up: the
    /// lobby hears nothing while the link is down. `rulesets` are the
    /// game's (`saito_match::ruleset::Rulesets::of`), which the settings'
    /// ruleset is one of the game's by.
    pub fn new(role: Role, content: &Arc<Content>, rulesets: Arc<Rulesets>, settings: Settings, side: Side, entropy: u64, timeout: Duration) -> Lobby {
        let mut nonces = Nonces { entropy, count: 0 };
        let nonce = nonces.next_u64();
        let problems = if settings.random_battle.is_some() { Vec::new() } else { settings.checked(content, &rulesets, &side).problems };
        Lobby {
            content: content.clone(),
            rulesets,
            compat: Compat::new(content, role),
            mine: settings,
            stamp: 0,
            ready: false,
            my_modern: false,
            my_auto_charge: false,
            name: String::new(),
            revision: 0,
            theirs: None,
            side,
            problems,
            nonces,
            nonce,
            phase: Phase::Lobby,
            their_hello: None,
            their_reveal: None,
            start_digest: 0,
            loading: (0, false),
            their_loading: None,
            their_frame: false,
            started: false,
            agreed_with: 0,
            wire: Arc::default(),
            playing: false,
            their_reopened: false,
            tail: None,
            their_clock: None,
            ping: None,
            outgoing: Vec::new(),
            changed: true,
            sent: None,
            start: None,
            heard: None,
            timeout,
            waits_on_content: false,
            their_content: None,
            their_backgrounds: None,
            updated_against: None,
        }
    }

    /// Wait on a peer whose content's hash isn't this one's, all else the same, instead of refusing it at once
    /// (docs/design/content-deployment.md §5, "Netplay"): nothing of its lobby is taken while the hashes differ,
    /// and its hash is told ([`Lobby::their_content`]), for the host to find which revision each plays. The host
    /// then plays the other's ([`Lobby::replace_content`]), waits for the other to take this one's, or refuses
    /// ([`Lobby::refuse_content`]).
    ///
    /// A peer whose background pool isn't this one's, its content's hash the same, is waited on too: its pool is
    /// told ([`Lobby::their_backgrounds`]), for the host to take every game's newest content, rebuild the pool and
    /// play the game loaded again on it where that changed anything ([`Lobby::replace_content`]), and say it has
    /// ([`Lobby::updated_backgrounds`]). Both peers do, so both come to the same pool without saying which game
    /// differs; while the other's pool stays the one this host took the newest content against, it is waited on
    /// (the other may be taking it too), and refused only where this host couldn't have something.
    ///
    /// Nothing on the wire changes: each peer says its own content and pool, as always, and a peer that doesn't
    /// wait refuses as before.
    pub fn wait_on_content(&mut self, wait: bool) {
        self.waits_on_content = wait;
    }

    /// The other peer's content's hash, while it isn't this one's and this lobby waits on it.
    pub fn their_content(&self) -> Option<ContentHash> {
        self.their_content.filter(|_| matches!(self.phase, Phase::Lobby))
    }

    /// The other peer's background pool's identity, while it isn't this one's (their content's hash the same),
    /// this lobby waits on it, and this host hasn't taken every game's newest content against it
    /// ([`Lobby::updated_backgrounds`]): the host is to.
    pub fn their_backgrounds(&self) -> Option<u64> {
        self.their_backgrounds.filter(|_| matches!(self.phase, Phase::Lobby))
    }

    /// The host has taken every game's newest content it could, against the other peer's background pool
    /// `theirs` ([`Lobby::their_backgrounds`]), and plays the game loaded again on it where that changed anything
    /// ([`Lobby::replace_content`], first); `failed` is what it couldn't have, and why. While the other's pool is
    /// still `theirs`, and isn't this one's, the other is waited on (it may be taking the newest content too); and
    /// where something couldn't be had, the match is refused for it (`Reason::DifferentContent`, both sides). A
    /// pool of theirs that changes and still differs is told again.
    pub fn updated_backgrounds(&mut self, theirs: u64, failed: Option<String>) {
        self.updated_against = Some((theirs, failed));
        self.their_backgrounds = None;
    }

    /// Refuse the other peer for its content (it can't be had, or the two can't agree on one), with `detail` for
    /// the log: both lobbies fail, the other's player told the content differs.
    pub fn refuse_content(&mut self, detail: &str) {
        self.fail(Failure { reason: Reason::DifferentContent, detail: format!("can't play: {detail}") }, true);
    }

    /// Play `content` from now (the other peer's, which this host has taken: docs/design/content-deployment.md
    /// §5), with the game's `rulesets` and this player's `side` as they are of it. Only in the lobby, before a
    /// match is agreed; this player isn't ready any more, and says so.
    pub fn replace_content(&mut self, content: &Arc<Content>, rulesets: Arc<Rulesets>, side: Side) {
        if self.settled() {
            return;
        }
        self.content = content.clone();
        self.compat = Compat::new(content, self.compat.role);
        self.rulesets = rulesets;
        self.side = side;
        (self.their_content, self.their_backgrounds) = (None, None);
        self.check();
        self.change(false);
    }

    pub fn role(&self) -> Role {
        self.compat.role
    }

    /// The match's settings as they stand: the ones both players see, once
    /// each peer has heard the other.
    pub fn settings(&self) -> &Settings {
        &self.mine
    }

    pub fn ready(&self) -> bool {
        self.ready
    }

    pub fn their_ready(&self) -> bool {
        self.theirs.as_ref().is_some_and(|t| t.ready)
    }

    /// Whether the other peer's lobby has been heard: the other player is
    /// there.
    pub fn their_present(&self) -> bool {
        self.theirs.is_some()
    }

    /// The other player's name, as their lobby said it last ([`player_name`]:
    /// shown, never taken for who they are).
    pub fn their_name(&self) -> Option<&str> {
        self.theirs.as_ref().map(|t| t.name.as_str())
    }

    /// The round trip to the other peer as the lobby's messages time it
    /// (`crate::connection`): none until one has gone and come back.
    pub fn ping(&self) -> Option<Ping> {
        self.ping
    }

    /// The side this player brings, from now (another build). Nothing of it
    /// is said to the other peer; a ready player is no longer ready (their
    /// ready mark was for the side they had), which takes back an agreement
    /// not yet revealed. It is checked under the settings' ruleset
    /// ([`Lobby::problems`]).
    pub fn set_side(&mut self, side: Side) {
        if side != self.side && !self.settled() {
            self.side = side;
            self.check();
            if self.ready {
                self.change(false);
            }
        }
    }

    /// What is wrong with this player's build under the match's settings,
    /// typed (`saito_match::Wrong`, with the setup field and the entry each
    /// is of), for a host to word in its player's language; none: it can be
    /// played. What the ruleset doesn't allow is among them (one problem for
    /// each item, `Wrong::NotAllowed`; a build of two versions under one
    /// version per build, `Wrong::Mixed`). A player whose build has problems
    /// can't be ready. It is checked again whenever the build ([`Lobby::set_side`])
    /// or the settings (a change of this player's, or one of the other's
    /// adopted) change.
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    /// This player's build, as the match plays it: what a host shows of it
    /// in the lobby.
    pub fn side(&self) -> &Side {
        &self.side
    }

    /// The game's rulesets, which the settings' ruleset is one of the game's
    /// by.
    pub fn rulesets(&self) -> &Arc<Rulesets> {
        &self.rulesets
    }

    /// Check this player's build as the settings stand.
    fn check(&mut self) {
        self.problems = if self.mine.random_battle.is_some() {
            Vec::new()
        } else {
            self.mine.checked(&self.content, &self.rulesets, &self.side).problems
        };
    }

    /// Say this player's name ([`player_name`] of it) to the other peer.
    /// Not in the middle of agreeing: a name stays as it was agreed with.
    pub fn set_name(&mut self, name: &str) {
        let name = player_name(name);
        if name != self.name && matches!(self.phase, Phase::Lobby) {
            self.name = name;
            self.revision += 1;
            self.changed = true;
        }
    }

    /// Change the match's settings, the host alone (false, and nothing
    /// changes, for a joiner: it plays the host's): the joiner adopts them,
    /// both players' ready marks clear, and an agreement not yet revealed
    /// is taken back.
    pub fn propose(&mut self, settings: Settings) -> bool {
        if self.compat.role == Role::Join {
            return false;
        }
        if settings != self.mine && !self.settled() {
            self.put(settings);
        }
        true
    }

    /// Hold `settings` as the host's change, of a stamp above every one
    /// seen: [`Lobby::propose`]'s, once it is a change.
    fn put(&mut self, settings: Settings) {
        self.mine = settings;
        self.check();
        self.stamp = self.stamp.max(self.theirs.as_ref().map_or(0, |t| t.stamp)) + 1;
        // (The other's mark clears when it adopts them; until it says so, it
        // isn't ready for these.)
        if let Some(t) = &mut self.theirs {
            t.ready = false;
        }
        self.change(false);
    }

    /// Change the round wins the match's set is first to (1 to
    /// [`saito_match::MAX_FIRST_TO`]; each place left to the seed), the
    /// host alone: [`Lobby::propose`] of the settings with that.
    pub fn set_first_to(&mut self, wins: u8) -> bool {
        let mut settings = self.mine.clone();
        settings.set_first_to(wins);
        self.propose(settings)
    }

    /// Change whether the players see each other's setups, the host alone:
    /// [`Lobby::propose`] of the settings with that.
    pub fn set_open_setups(&mut self, open_setups: bool) -> bool {
        self.propose(Settings { open_setups, ..self.mine.clone() })
    }

    /// Change the custom screen's time limit (seconds, one of
    /// `saito_match::CUSTOM_SCREEN_TIMES`, or none), the host alone:
    /// [`Lobby::propose`] of the settings with that.
    pub fn set_custom_screen_time(&mut self, custom_screen_time: Option<u16>) -> bool {
        self.propose(Settings { custom_screen_time, ..self.mine.clone() })
    }

    /// Change the match's ruleset, the host alone: [`Lobby::propose`] of the
    /// settings with it. This player's build is checked again under it
    /// ([`Lobby::problems`]), and so is the other's by its own peer.
    pub fn set_ruleset(&mut self, ruleset: Ruleset) -> bool {
        self.propose(Settings { ruleset, ..self.mine.clone() })
    }

    /// Change the Dark Soul AI (Auto Battle Data) rule mode, the host alone.
    pub fn set_abd_mode(&mut self, abd_mode: saito_match::AbdMode) -> bool {
        if !abd_mode.allowed_for(&self.mine.game) {
            return false;
        }
        self.propose(Settings { abd_mode, ..self.mine.clone() })
    }

    /// Change the per-round ABD high-class/dark chip repeat hard cap, the host alone.
    pub fn set_abd_chip_cap(&mut self, abd_chip_cap: Option<u8>) -> bool {
        if !saito_match::abd_mode::chip_cap_allowed(&self.mine.game, abd_chip_cap) {
            return false;
        }
        self.propose(Settings { abd_chip_cap, ..self.mine.clone() })
    }

    /// Change the per-effect ChargeShot Addition probability fix bitmask, the host alone.
    pub fn set_cs_prob_fix(&mut self, cs_prob_fix: saito_match::CsProbFix) -> bool {
        if !cs_prob_fix.allowed_for(&self.mine.game) {
            return false;
        }
        self.propose(Settings { cs_prob_fix, ..self.mine.clone() })
    }

    /// Change whether EXE4 All Guard patch card effect is disabled (Legacy Collection), the host alone.
    pub fn set_all_guard_disabled(&mut self, all_guard_disabled: bool) -> bool {
        if !saito_match::capabilities::for_game(&self.mine.game).all_guard_toggle {
            return false;
        }
        self.propose(Settings { all_guard_disabled, ..self.mine.clone() })
    }

    /// Change whether EXE5 refused dimming dark chip cut-in is consumed after one trigger (Legacy Collection), the host alone.
    pub fn set_dark_cut_in_fix(&mut self, dark_cut_in_fix: bool) -> bool {
        if !saito_match::capabilities::for_game(&self.mine.game).dark_cut_in_fix {
            return false;
        }
        self.propose(Settings { dark_cut_in_fix, ..self.mine.clone() })
    }

    /// Change whether EXE6 ElcPuls2 uses Legacy Collection 60-tick hold time (`false` = Original GBA 5 ticks), the host alone.
    pub fn set_elcpuls2_lc(&mut self, elcpuls2_lc: bool) -> bool {
        if !saito_match::capabilities::for_game(&self.mine.game).elcpuls2_lc_toggle {
            return false;
        }
        self.propose(Settings { elcpuls2_lc, ..self.mine.clone() })
    }

    /// Change whether EXE1/EXE2 screen-dimming Cut-In is enabled (`false` = Original, `true` = Cut-In), the host alone.
    pub fn set_cut_in_enabled(&mut self, cut_in_enabled: bool) -> bool {
        if !saito_match::capabilities::for_game(&self.mine.game).cut_in_toggle {
            return false;
        }
        self.propose(Settings { cut_in_enabled, ..self.mine.clone() })
    }

    /// Change whether EXE2 Prism splash damage causes mercy flashing (`false` = Original GBA, `true` = Legacy Collection), the host alone.
    pub fn set_prism_flash(&mut self, prism_flash: bool) -> bool {
        if !saito_match::capabilities::for_game(&self.mine.game).prism_flash_toggle {
            return false;
        }
        self.propose(Settings { prism_flash, ..self.mine.clone() })
    }

    /// Change whether EXE2 SonicBoom lingers on AquaBall/ElecBall/HeatBall to stack 999 (`false` = Off, `true` = On), the host alone.
    pub fn set_balloon_999(&mut self, balloon_999: bool) -> bool {
        if !saito_match::capabilities::for_game(&self.mine.game).balloon_999_toggle {
            return false;
        }
        self.propose(Settings { balloon_999, ..self.mine.clone() })
    }

    /// Change whether EXE4.5 Real Operation attack charge commands stay active until toggled off (`false` = Off, `true` = On), the host alone.
    pub fn set_real_op_auto_charge(&mut self, real_op_auto_charge: bool) -> bool {
        if !saito_match::capabilities::for_game(&self.mine.game).real_op_auto_charge_toggle {
            return false;
        }
        self.propose(Settings { real_op_auto_charge, ..self.mine.clone() })
    }

    /// Change the EXE3 screen-dimming counter rule (`TimingGuard`, `CutIn`, or `Both`), the host alone.
    pub fn set_dimming_counter(&mut self, dimming_counter: saito_match::DimmingCounterMode) -> bool {
        if !saito_match::capabilities::for_game(&self.mine.game).dimming_counter_toggle {
            return false;
        }
        self.propose(Settings { dimming_counter, ..self.mine.clone() })
    }

    /// Change the EXE3 NetBattle stage weight-class pool (`TriBattle`, `Light`, `Middle`, `Heavy`, or `All`), the host alone.
    pub fn set_stage_weight_class(&mut self, stage_weight_class: saito_match::StageWeightClass) -> bool {
        if !saito_match::capabilities::for_game(&self.mine.game).stage_weight_class {
            return false;
        }
        self.propose(Settings { stage_weight_class, ..self.mine.clone() })
    }

    /// Change whether EXE5 outdoor sunlight is active (`true` = Sunny, `false` = Indoor), the host alone.
    pub fn set_sun_enabled(&mut self, sun_enabled: bool) -> bool {
        if !saito_match::capabilities::for_game(&self.mine.game).ds_sun_toggle {
            return false;
        }
        self.propose(Settings { sun_enabled, ..self.mine.clone() })
    }

    /// Change whether EXE5DS Shout forces Tier 3 / Full Synchro (`true`) or uses real 3-tier volume (`false`), the host alone.
    pub fn set_ds_shout_max_only(&mut self, ds_shout_max_only: bool) -> bool {
        if !saito_match::capabilities::for_game(&self.mine.game).ds_shout_toggle {
            return false;
        }
        self.propose(Settings { ds_shout_max_only, ..self.mine.clone() })
    }

    /// Change the EXE4 tournament hologram-grid battle intro mode (`Off` / `Auto` / `On`), the host alone.
    pub fn set_tournament_intro(&mut self, tournament_intro: saito_battle::setup::TournamentIntroMode) -> bool {
        self.propose(Settings { tournament_intro, ..self.mine.clone() })
    }

    /// Change whether Modern Mode is allowed in this lobby, the host alone.
    pub fn set_modern_mode(&mut self, modern_mode: bool) -> bool {
        self.propose(Settings { modern_mode, ..self.mine.clone() })
    }

    /// Declare whether this player intends to use Modern Mode when allowed by the lobby.
    pub fn set_modern_active(&mut self, active: bool) {
        if active != self.my_modern && !self.settled() {
            self.my_modern = active;
            self.change(false);
        }
    }

    /// Whether this player has Modern Mode enabled for the current lobby (`my_modern && settings.modern_mode`).
    pub fn my_modern_active(&self) -> bool {
        self.my_modern && self.mine.modern_mode
    }

    /// Whether the opponent currently has Modern Mode enabled (`their.modern_active && settings.modern_mode`).
    pub fn their_modern_active(&self) -> bool {
        self.mine.modern_mode && self.theirs.as_ref().is_some_and(|t| t.modern_active)
    }

    /// Declare whether this player intends to use EXE4.5 Auto Charge when allowed by the lobby.
    pub fn set_auto_charge_active(&mut self, active: bool) {
        if active != self.my_auto_charge && !self.settled() {
            self.my_auto_charge = active;
            self.change(false);
        }
    }

    /// Whether this player has EXE4.5 Auto Charge enabled for the current lobby.
    pub fn my_auto_charge_active(&self) -> bool {
        self.my_auto_charge
            && self.mine.real_op_auto_charge
            && saito_match::capabilities::for_game(&self.mine.game).real_op_auto_charge_toggle
    }

    /// Whether the opponent currently has EXE4.5 Auto Charge enabled for the current lobby.
    pub fn their_auto_charge_active(&self) -> bool {
        self.mine.real_op_auto_charge
            && saito_match::capabilities::for_game(&self.mine.game).real_op_auto_charge_toggle
            && self.theirs.as_ref().is_some_and(|t| t.auto_charge_active)
    }

    /// Ready (or not) to play the settings as they stand. A player whose
    /// build can't be played as they stand ([`Lobby::problems`]) can't be
    /// ready: false, and the mark stays clear. True: the mark is as asked.
    pub fn set_ready(&mut self, ready: bool) -> bool {
        if ready && !self.problems.is_empty() {
            return false;
        }
        if ready != self.ready && !self.settled() {
            self.change(ready);
        }
        self.ready == ready
    }

    /// This player leaves: the lobby, a match being played, or its result.
    /// The other peer is told, and both lobbies end ([`Reason::Left`] here,
    /// [`Reason::OpponentLeft`] there). What it says is in
    /// [`Lobby::outgoing`], to send before the link is dropped.
    pub fn leave(&mut self) {
        self.fail(Failure { reason: Reason::Left, detail: "this player left".into() }, true);
    }

    /// The lobby ends without a match, for `failure`; `refuse`: the other
    /// peer is told (a few times: datagrams get lost).
    fn fail(&mut self, failure: Failure, refuse: bool) {
        if matches!(self.phase, Phase::Failed(_)) {
            return;
        }
        if refuse {
            let mut refusal = vec![Kind::Refuse as u8];
            let mut w = Writer(&mut refusal);
            self.compat.write(&mut w);
            w.put(&(Refusal::saying(&failure.reason) as u8));
            w.put(&failure.detail);
            for _ in 0..3 {
                self.outgoing.push(refusal.clone());
            }
        }
        self.phase = Phase::Failed(failure);
    }

    /// Current EXE6 Random Battle pre-battle prep state, if in prep phase.
    pub fn random_prep(&self) -> Option<RandomPrepState> {
        match &self.phase {
            Phase::RandomPrep(p) => Some(p.state()),
            _ => None,
        }
    }

    /// Update this player's Regular/Tag marks during Random Battle prep (validated against 30 MB / 60 MB).
    pub fn set_random_marks(&mut self, marks: saito_match::random_battle::RandomMarks) -> Result<(), String> {
        let Phase::RandomPrep(p) = &mut self.phase else {
            return Err("not in random battle prep".into());
        };
        saito_match::random_battle::validate_marks(&self.content, &p.folder, marks)?;
        p.my_marks = marks;
        p.my_ready = false;
        self.changed = true;
        Ok(())
    }

    /// Confirm (or unconfirm) this player's Random Battle prep setup.
    pub fn set_random_ready(&mut self, ready: bool) {
        if let Phase::RandomPrep(p) = &mut self.phase
            && p.my_ready != ready
        {
            p.my_ready = ready;
            self.changed = true;
        }
    }

    /// Whether the lobby's part is over (in random prep, agreed, or failed): lobby settings no longer change.
    fn settled(&self) -> bool {
        matches!(self.phase, Phase::RandomPrep(_) | Phase::Done(_) | Phase::Failed(_))
    }

    /// This peer's lobby state changes (`ready` now): a new revision, said
    /// at once; an agreement not yet played is taken back.
    fn change(&mut self, ready: bool) {
        self.ready = ready;
        self.revision += 1;
        self.changed = true;
        self.back_to_lobby();
    }

    /// Back to the lobby from a commitment: a Reveal sent is spent (the
    /// next agreement reveals a fresh nonce).
    fn back_to_lobby(&mut self) {
        if let Phase::Reveal(..) = self.phase {
            self.nonce = self.nonces.next_u64();
        }
        if matches!(self.phase, Phase::Hello(_) | Phase::Reveal(..)) {
            self.phase = Phase::Lobby;
        }
    }

    // ---- Loading -----------------------------------------------------------------

    /// Say how far this host is with loading the agreed match, from 0 to 1
    /// (short of done: [`Lobby::set_loaded`] says that). Before the match
    /// is agreed there is nothing to load, and this says nothing.
    pub fn set_loading(&mut self, fraction: f32) {
        let parts = (fraction.clamp(0.0, 1.0) * LOADING_PARTS) as u8;
        if matches!(self.phase, Phase::Done(_)) && !self.loading.1 && parts != self.loading.0 {
            self.loading.0 = parts;
            self.changed = true;
        }
    }

    /// This host has loaded the agreed match: it is ready for its first
    /// tick. (Before the match is agreed there is nothing to have loaded,
    /// and this says nothing.)
    pub fn set_loaded(&mut self) {
        if matches!(self.phase, Phase::Done(_)) && !self.loading.1 {
            self.loading = (LOADING_PARTS as u8, true);
            self.changed = true;
        }
    }

    /// How far this host's loading is, as it said: 0 to 1.
    pub fn loading(&self) -> f32 {
        self.loading.0 as f32 / LOADING_PARTS
    }

    /// How far the other host is with loading the agreed match, 0 to 1 (0
    /// until it has said).
    pub fn their_loading(&self) -> f32 {
        if self.their_loaded() {
            return 1.0;
        }
        self.their_load().map_or(0.0, |(parts, _)| parts as f32 / LOADING_PARTS)
    }

    /// Whether the other host has loaded: it said so, or it has started.
    pub fn their_loaded(&self) -> bool {
        self.their_frame || self.their_load().is_some_and(|(_, loaded)| loaded)
    }

    /// The other's loading of this agreement, if it has said (what it said
    /// of another match, by its seed, is none of this one's).
    fn their_load(&self) -> Option<(u8, bool)> {
        let Phase::Done(a) = &self.phase else { return None };
        self.their_loading.filter(|(seed, ..)| *seed == a.seed).map(|(_, _, parts, loaded)| (parts, loaded))
    }

    // ---- The match, and the lobby again ---------------------------------------------

    /// The channel of the match that starts ([`Status::Start`]), for its
    /// `NetPlayer`: once a match. None before a match starts, and once its
    /// channel is out.
    pub fn channel(&mut self) -> Option<MatchChannel> {
        let Phase::Done(a) = &self.phase else { return None };
        if !self.started || self.playing {
            return None;
        }
        self.playing = true;
        Some(MatchChannel { wire: self.wire.clone(), seed: a.seed, taken: Vec::new() })
    }

    /// Back to the lobby after the match this lobby started: its set is
    /// over, or it stopped with the link still up (the other player left
    /// the match, its player gave up on the other's silence, the engine
    /// stopped). The host has dropped the match's player. The same two
    /// players are in the lobby again on the same link: the settings as
    /// they were, nobody ready, each free to bring another build
    /// ([`Lobby::set_side`]); what they agree next is a new match, of
    /// another seed. The match's channel is cut off. False, and nothing
    /// changes, where no match was started.
    ///
    /// The other player comes back when their host says: until then they
    /// are not ready, and this peer says its player's last frame of the
    /// match again with its lobby's messages (the module's docs).
    pub fn reopen(&mut self) -> bool {
        if !(self.started && matches!(self.phase, Phase::Done(_))) {
            return false;
        }
        // What the match's player said last still goes out; then the
        // match's frames are nobody's.
        let wire = std::mem::take(&mut self.wire);
        {
            let mut wire = lock(&wire);
            self.outgoing.append(&mut wire.outgoing);
            self.tail = if self.their_reopened { None } else { wire.last.take() };
        }
        self.phase = Phase::Lobby;
        self.nonce = self.nonces.next_u64();
        (self.started, self.playing, self.their_reopened) = (false, false, false);
        (self.loading, self.their_loading, self.their_frame) = ((0, false), None, false);
        (self.their_hello, self.their_reveal) = (None, None);
        // (The other player's mark was for the match that was played.)
        if let Some(t) = &mut self.theirs {
            t.ready = false;
        }
        self.change(false);
        true
    }

    /// Whether the other peer was heard back in its lobby while this one's
    /// match is still up ([`Status::Playing`]): the other player is waiting
    /// there. If this peer's match isn't over, it never will be: the other
    /// ended it on its side (its player stopped), and the host ends it here
    /// ([`Lobby::reopen`]).
    pub fn their_reopened(&self) -> bool {
        self.their_reopened
    }

    /// Say whether the host's link is down and being made again, and for
    /// how long: the match's player then waits for it
    /// (`netplay::Channel::reconnecting`) and says so (`NetStatus`). A host
    /// says it every frame, from its link.
    pub fn set_link_down(&mut self, down: Option<Reconnecting>) {
        lock(&self.wire).down = down;
    }

    // ---- The datagrams -----------------------------------------------------------

    /// The datagrams to send now, in order: the lobby's, and the frames the
    /// match's player sent since (a host takes them after it has ticked the
    /// player, so a frame goes out in the host's frame it was made in).
    pub fn outgoing(&mut self) -> Vec<Vec<u8>> {
        let mut out = std::mem::take(&mut self.outgoing);
        out.append(&mut lock(&self.wire).outgoing);
        out
    }

    /// Take a datagram from the other peer, arrived at `now`: every one the
    /// link brings, a match's frames too (the other peer sends them once it
    /// has started: it has loaded; and they are the match's channel's).
    pub fn receive(&mut self, now: Instant, datagram: &[u8]) {
        let Some((&kind, body)) = datagram.split_first() else { return };
        if matches!(self.phase, Phase::Failed(_)) {
            return;
        }
        self.start.get_or_insert(now);
        self.heard = Some(now);
        match Kind::of(kind) {
            Some(Kind::Refuse) => self.heard_refusal(body),
            Some(Kind::Lobby) => self.heard_lobby(now, body),
            Some(Kind::Hello) => self.heard_hello(body),
            Some(Kind::Reveal) => self.heard_reveal(body),
            Some(Kind::Loading) => self.heard_loading(body),
            Some(Kind::RandomPrep) => self.heard_random_prep(body),
            Some(Kind::Frame) => self.heard_frame(datagram),
            None => {}
        }
    }

    /// A match's frame: the agreed match's (the other peer has started it)
    /// goes to its channel; one of a match that is over, or that this peer
    /// never agreed, is nobody's.
    fn heard_frame(&mut self, datagram: &[u8]) {
        let Phase::Done(a) = &self.phase else { return };
        let Some(frame) = match_frame(a.seed, datagram) else { return };
        self.their_frame = true;
        keep(&mut lock(&self.wire).incoming, frame.to_vec());
    }

    /// Their compatibility fields: refused (and this lobby failed) where
    /// this peer can't play with them.
    fn compatible(&mut self, theirs: &Compat) -> bool {
        // (Content of another hash, or another background pool, all else the same, waited on where the host would.)
        let alike = theirs.protocol == self.compat.protocol
            && netplay_line(&theirs.engine) == netplay_line(&self.compat.engine)
            && theirs.game == self.compat.game
            && theirs.role != self.compat.role;
        let other_content = alike && theirs.content != self.compat.content;
        let other_backgrounds = alike && !other_content && theirs.backgrounds != self.compat.backgrounds;
        (self.their_content, self.their_backgrounds) = (None, None);
        if other_content && self.waits_on_content {
            self.their_content = Some(theirs.content);
            return false;
        }
        if other_backgrounds && self.waits_on_content {
            match &self.updated_against {
                // (Every game's newest content was taken against this pool of theirs, and the two still differ:
                // what couldn't be had is why, else they are waited on.)
                Some((against, failed)) if *against == theirs.backgrounds => {
                    if let Some(why) = failed.clone() {
                        let detail = format!(
                            "can't play: the other side has other backgrounds (its pool {:016x}, this one's {:016x}), and this side couldn't take every game's newest content: {why}",
                            theirs.backgrounds, self.compat.backgrounds
                        );
                        self.fail(Failure { reason: Reason::DifferentContent, detail }, true);
                    }
                }
                _ => self.their_backgrounds = Some(theirs.backgrounds),
            }
            return false;
        }
        match self.compat.mismatch(theirs) {
            Some(mut failure) => {
                failure.detail = format!("can't play: {}", failure.detail);
                self.fail(failure, true);
                false
            }
            None => true,
        }
    }

    /// The other peer refuses: why, as this player is told it.
    fn heard_refusal(&mut self, body: &[u8]) {
        let mut r = Reader::new(body);
        let Ok(theirs) = self.compat.read(&mut r) else { return };
        // (A peer of another protocol: whatever it refuses for, in whatever
        // words, that is why.)
        if theirs.protocol != self.compat.protocol {
            let detail = format!("the other side refused, speaking netplay protocol {} (this one speaks {})", theirs.protocol, self.compat.protocol);
            return self.fail(Failure { reason: Reason::DifferentVersion, detail }, false);
        }
        let (Ok(reason), Ok(detail)) = (r.get::<u8>(), r.get::<String>()) else { return };
        let reason = Refusal::of(reason).map_or(Reason::Protocol, |r| r.heard(&theirs, &self.problems));
        self.fail(Failure { reason, detail: format!("the other side refused: {detail}") }, false);
    }

    fn heard_lobby(&mut self, now: Instant, body: &[u8]) {
        let mut r = Reader::new(body);
        let Ok(compat) = self.compat.read(&mut r) else { return };
        if !self.compatible(&compat) {
            return;
        }
        let (Ok(revision), Ok(ready), Ok(stamp), Ok(settings), Ok(name), Ok(clock), Ok(echoes)) =
            (r.get::<u32>(), r.get::<bool>(), r.get::<u32>(), r.bytes(), r.get::<String>(), r.get::<u32>(), r.get::<bool>())
        else {
            return;
        };
        // The round trip: their clock, to say back; and this peer's, said
        // back with how long they held it.
        self.their_clock = Some((clock, now));
        if echoes && let (Ok(mine), Ok(held)) = (r.get::<u32>(), r.get::<u32>()) {
            let sample = self.clock(now).wrapping_sub(mine).saturating_sub(held);
            // (A clock said back from before this lobby's is nothing.)
            if sample < self.timeout.as_millis() as u32 {
                self.ping = Some(Ping::after(self.ping, sample as f64));
            }
        }
        let modern_active = r.get::<bool>().unwrap_or(false);
        let auto_charge_active = r.get::<bool>().unwrap_or(false);
        // The other's lobby went on after the revision this peer agreed the
        // match with.
        if matches!(self.phase, Phase::Done(_)) && revision > self.agreed_with {
            if self.started {
                // The match was started, and the other is back in its lobby:
                // it has ended the match on its side. This peer is in it
                // until its host says (`reopen`).
                self.their_reopened = true;
            } else {
                // It never took the match for agreed (a peer that did says
                // nothing of its lobby until the match is over). Back to the
                // lobby with it.
                self.phase = Phase::Lobby;
                self.nonce = self.nonces.next_u64();
                (self.loading, self.their_loading, self.their_frame) = ((0, false), None, false);
                (self.their_hello, self.their_reveal) = (None, None);
                self.wire = Arc::default();
                self.change(false);
            }
        }
        if self.settled() || self.theirs.as_ref().is_some_and(|t| revision <= t.revision) {
            return;
        }
        // (The other is in its lobby: whatever match was played, it has
        // ended it, and needs no more of it.)
        self.tail = None;
        let mut settings = match Settings::from_bytes(&self.content, &self.rulesets, settings) {
            Ok(settings) => settings,
            Err(why) => return self.fail(Failure { reason: Reason::Protocol, detail: format!("can't play: the other side's settings don't read here: {why}") }, true),
        };
        // (The ruleset comes without its name: where its rules are the ones
        // this side holds, it keeps this side's name for them.)
        if settings.ruleset.same_rules(&self.mine.ruleset) {
            settings.ruleset.name = self.mine.ruleset.name.clone();
        }
        // The settings are the host's: the joiner adopts the host's of a
        // higher stamp, or any that differ from its own (its own first ones,
        // before it heard the host's); the host takes none of the joiner's,
        // which only say whether the joiner holds the host's yet.
        if self.compat.role == Role::Join && (stamp > self.stamp || settings != self.mine || self.legacy_join_probe()) {
            let differ = settings != self.mine;
            self.stamp = stamp;
            self.mine = settings.clone();
            // (This player's build, as the match would now play it.)
            if differ {
                self.check();
            }
            // (Said back at once, so the host sees them adopted; a player who
            // was ready was ready for the settings before.)
            self.change(self.ready && !differ);
        }
        self.theirs = Some(Theirs { revision, stamp, settings, ready, name: player_name(&name), modern_active, auto_charge_active });
        // (A commitment stands while the other's state is the one agreed.)
        if let Phase::Hello(c) | Phase::Reveal(c, _) = &self.phase
            && !(ready && c.revisions.1 == revision)
        {
            self.back_to_lobby();
        }
    }

    fn heard_hello(&mut self, body: &[u8]) {
        let mut r = Reader::new(body);
        let Ok(compat) = self.compat.read(&mut r) else { return };
        if !self.compatible(&compat) {
            return;
        }
        let (Ok(theirs), Ok(mine), Ok(first_to), Ok(commitment)) = (r.get::<u32>(), r.get::<u32>(), r.get::<u8>(), r.bytes()) else { return };
        let Ok(commitment) = <[u8; 32]>::try_from(commitment) else { return };
        match &self.phase {
            // After the match is agreed: the other hasn't our Reveal.
            Phase::RandomPrep(p) => self.outgoing.push(p.answer.clone()),
            Phase::Done(a) => self.outgoing.push(a.answer.clone()),
            _ => self.their_hello = Some(((theirs, mine), first_to, commitment)),
        }
    }

    fn heard_reveal(&mut self, body: &[u8]) {
        match &self.phase {
            Phase::RandomPrep(p) => self.outgoing.push(p.answer.clone()),
            Phase::Done(a) => self.outgoing.push(a.answer.clone()),
            _ => self.their_reveal = Some(body.to_vec()),
        }
    }

    fn heard_random_prep(&mut self, body: &[u8]) {
        let mut r = Reader::new(body);
        let (Ok(seed), Ok(ready), Ok(reg), Ok(ta), Ok(tb)) = (r.get::<u32>(), r.get::<bool>(), r.get::<u8>(), r.get::<u8>(), r.get::<u8>()) else { return };
        match &mut self.phase {
            Phase::RandomPrep(p) if p.seed == seed => {
                p.their_ready = ready;
                if ready {
                    let regular = (reg != 0xFF).then_some(reg);
                    let tags = (ta != 0xFF && tb != 0xFF).then_some((ta, tb));
                    p.their_marks = saito_match::random_battle::RandomMarks { regular, tags };
                }
            }
            Phase::Done(a) if a.seed == seed => {
                if let Some(ans) = &a.prep_answer {
                    self.outgoing.push(ans.clone());
                }
            }
            _ => {}
        }
    }

    fn heard_loading(&mut self, body: &[u8]) {
        let mut r = Reader::new(body);
        let (Ok(seed), Ok(digest), Ok(parts), Ok(loaded)) = (r.get::<u32>(), r.get::<u64>(), r.get::<u8>(), r.get::<bool>()) else { return };
        // (Loading only goes on: a datagram that comes late takes nothing
        // back.)
        let before = self.their_loading.filter(|(s, ..)| *s == seed);
        let (parts, loaded) = before.map_or((parts, loaded), |(_, _, p, l)| (parts.max(p), loaded || l));
        self.their_loading = Some((seed, digest, parts, loaded));
    }

    /// This peer's clock, in milliseconds since its lobby began, at `now`.
    fn clock(&self, now: Instant) -> u32 {
        now.duration_since(self.start.unwrap_or(now)).as_millis() as u32
    }

    /// Where it stands at `now`, having said what is due (`outgoing`).
    pub fn poll(&mut self, now: Instant) -> Status<'_> {
        let start = *self.start.get_or_insert(now);
        if !matches!(self.phase, Phase::Failed(_)) {
            match self.phase {
                Phase::RandomPrep(_) => self.prep_step(now),
                Phase::Done(_) => self.load(now),
                _ => self.step(now),
            }
            // (While a match is up, the other's silence is its player's and
            // the link's to judge.)
            if !self.started && !matches!(self.phase, Phase::Failed(_)) && now.duration_since(self.heard.unwrap_or(start)) >= self.timeout {
                self.fail(Failure { reason: Reason::NoAnswer, detail: "no answer from the other side".into() }, false);
            }
        }
        match &self.phase {
            Phase::RandomPrep(p) => Status::RandomPrep(p.state()),
            Phase::Done(_) if self.playing => Status::Playing,
            Phase::Done(a) if self.started => Status::Start(a),
            Phase::Done(a) => Status::Loading(a),
            Phase::Failed(failure) => Status::Failed(failure),
            _ => Status::Pending,
        }
    }

    fn step(&mut self, now: Instant) {
        // Agreed in the lobby: commit.
        if let Phase::Lobby = self.phase
            && let Some(t) = &self.theirs
            && t.ready
            && self.ready
            && t.stamp == self.stamp
            && t.settings == self.mine
        {
            let committed = self.commit(t.revision);
            self.phase = Phase::Hello(committed);
            self.changed = true;
        }
        // The other's Hello, once it is of this agreement: reveal.
        if let Phase::Hello(c) = &self.phase
            && let Some(((theirs, mine), first_to, commitment)) = &self.their_hello
            && (*mine, *theirs) == c.revisions
            && *first_to == c.settings.first_to()
        {
            let (c, commitment) = (c.clone(), *commitment);
            self.outgoing.push(c.reveal.clone());
            self.phase = Phase::Reveal(c, commitment);
        }
        // The other's Reveal, if it is of this agreement (one of another,
        // taken back since, came late), checked against its commitment.
        if let Phase::Reveal(c, commitment) = &self.phase
            && let Some(reveal) = self.their_reveal.take()
            && revealed_for(&reveal) == Some((c.revisions.1, c.revisions.0))
        {
            let (c, commitment) = (c.clone(), *commitment);
            if let Some(rank) = c.settings.random_battle {
                match self.start_random_prep(&c, &commitment, &reveal, rank) {
                    Ok(prep) => {
                        self.outgoing.push(prep.datagram());
                        self.phase = Phase::RandomPrep(Box::new(prep));
                        self.changed = false;
                        self.sent = Some(now);
                    }
                    Err(mut failure) => {
                        failure.detail = format!("can't play: {}", failure.detail);
                        self.fail(failure, true);
                    }
                }
                return;
            }
            match self.agree(&c, &commitment, &reveal) {
                Ok(a) => {
                    self.start_digest = a.set.start().digest();
                    self.phase = Phase::Done(Box::new(a));
                    self.agreed_with = c.revisions.1;
                    // (The loading is said at once.)
                    self.changed = true;
                }
                Err(mut failure) => {
                    failure.detail = format!("can't play: {}", failure.detail);
                    self.fail(failure, true);
                }
            }
            return;
        }
        // What is due: the lobby state when it changed and every RESEND,
        // with the Hello and the Reveal this peer is at; and after a match,
        // its player's last frame, until the other is heard in its lobby.
        if self.changed || self.sent.is_none_or(|t| now.duration_since(t) >= RESEND) {
            self.outgoing.push(self.lobby_datagram(now));
            if let Some(tail) = &self.tail {
                self.outgoing.push(tail.clone());
            }
            match &self.phase {
                Phase::Hello(c) => self.outgoing.push(c.hello.clone()),
                Phase::Reveal(c, _) => {
                    self.outgoing.push(c.hello.clone());
                    self.outgoing.push(c.reveal.clone());
                }
                _ => {}
            }
            self.changed = false;
            self.sent = Some(now);
        }
    }

    /// Drive EXE6 Random Battle pre-battle prep: send ready/marks heartbeats and, once both peers
    /// confirm, build both sides with their Regular/Tag marks and transition to `Phase::Done`.
    fn prep_step(&mut self, now: Instant) {
        let Phase::RandomPrep(p) = &self.phase else { return };
        if p.my_ready && p.their_ready {
            let prep_answer = p.datagram();
            // Send our final confirmed datagram immediately so the peer also finishes prep.
            self.outgoing.push(prep_answer.clone());
            let marks = if p.me == 0 { [p.my_marks, p.their_marks] } else { [p.their_marks, p.my_marks] };
            let built = saito_match::random_battle::build_match_sides_with_marks(&self.content, p.rank, p.seed, marks)
                .and_then(|sides| crate::netplay::netplay_setup_sides(&self.content, p.seed, &p.settings, sides));
            match built {
                Ok((set, m)) => {
                    let a = Agreement {
                        settings: p.settings.clone(),
                        seed: p.seed,
                        sides: m.sides.clone(),
                        side: p.me,
                        set,
                        m,
                        names: p.names.clone(),
                        answer: p.answer.clone(),
                        prep_answer: Some(prep_answer),
                        modern_players: p.modern_players,
                    };
                    self.start_digest = a.set.start().digest();
                    self.agreed_with = p.agreed_with;
                    self.phase = Phase::Done(Box::new(a));
                    self.changed = true;
                }
                Err(why) => {
                    let failure = Failure { reason: Reason::Protocol, detail: format!("can't play: {why}") };
                    self.fail(failure, true);
                }
            }
            return;
        }
        if self.changed || self.sent.is_none_or(|t| now.duration_since(t) >= RESEND) {
            self.outgoing.push(p.datagram());
            self.changed = false;
            self.sent = Some(now);
        }
    }

    fn start_random_prep(&self, c: &Committed, theirs: &[u8; 32], reveal: &[u8], rank: saito_match::RandomRank) -> Result<RandomPrep, Failure> {
        let failed = |reason: Reason, detail: String| Failure { reason, detail };
        if commitment(&c.hash, reveal) != *theirs {
            return Err(failed(Reason::Protocol, "the other side's Reveal doesn't match its commitment".into()));
        }
        let mut r = Reader::new(reveal);
        let bad = |e: std::io::Error| failed(Reason::Protocol, format!("the other side's Reveal doesn't decode ({e})"));
        let _revisions: (u32, u32) = (r.get().map_err(bad)?, r.get().map_err(bad)?);
        let nonce: u64 = r.get().map_err(bad)?;
        let _side_bytes = r.bytes().map_err(bad)?;
        r.finish().map_err(bad)?;
        let me = self.compat.role.side();
        let (host, join) = if me == 0 { (self.nonce, nonce) } else { (nonce, self.nonce) };
        let seed = seed(host, join);
        let folder = saito_match::random_battle::build_folder(&self.content, rank, seed)
            .map_err(|why| failed(Reason::Protocol, why))?;
        let their_name = self.their_name().unwrap_or("").to_string();
        let names = if me == 0 { [self.name.clone(), their_name] } else { [their_name, self.name.clone()] };
        let my_modern = self.my_modern && c.settings.modern_mode;
        let their_modern = self.their_modern_active() && c.settings.modern_mode;
        let modern_players = if me == 0 { [my_modern, their_modern] } else { [their_modern, my_modern] };
        Ok(RandomPrep {
            settings: c.settings.clone(),
            rank,
            seed,
            folder,
            me,
            names,
            answer: c.reveal.clone(),
            agreed_with: c.revisions.1,
            my_marks: saito_match::random_battle::RandomMarks::default(),
            my_ready: false,
            their_ready: false,
            their_marks: saito_match::random_battle::RandomMarks::default(),
            modern_players,
        })
    }

    /// The match is agreed: say how far this host's loading is, when it
    /// changed and every RESEND, until both have loaded; then it starts.
    /// Not a match the other peer's engine sets up differently. Through the
    /// match it goes on saying that it has loaded: the other peer may have
    /// missed it, and a peer whose player isn't sending frames (its host
    /// shows the result, and ticks nothing) is still heard on the link.
    fn load(&mut self, now: Instant) {
        let Phase::Done(a) = &self.phase else { return };
        let seed = a.seed;
        if let Some((_, theirs, ..)) = self.their_loading.filter(|(s, ..)| *s == seed)
            && theirs != self.start_digest
        {
            let detail = format!(
                "can't play: the two programs set the agreed match up differently (its start's digest {:016x} here, {theirs:016x} there): they aren't the same engine",
                self.start_digest
            );
            return self.fail(Failure { reason: Reason::DifferentVersion, detail }, true);
        }
        if self.changed || self.sent.is_none_or(|t| now.duration_since(t) >= RESEND) {
            let mut out = vec![Kind::Loading as u8];
            let mut w = Writer(&mut out);
            w.put(&seed);
            w.put(&self.start_digest);
            w.put(&self.loading.0);
            w.put(&self.loading.1);
            self.outgoing.push(out);
            self.changed = false;
            self.sent = Some(now);
        }
        if self.loading.1 && self.their_loaded() {
            self.started = true;
        }
    }

    // Exchange content hashes before we know the host's rules. Older hosts
    // only understand untagged settings. Never commit to this provisional
    // reply, and bump the revision on adoption even if our local rule matches.
    fn legacy_join_probe(&self) -> bool {
        if self.compat.role != Role::Join || self.theirs.is_some() {
            return false;
        }
        let caps = saito_match::capabilities::for_game(&self.mine.game);
        (!self.mine.cut_in_enabled && caps.legacy_cut_in)
            || (self.mine.real_op_auto_charge && caps.real_op_auto_charge_toggle)
    }

    fn lobby_datagram(&self, now: Instant) -> Vec<u8> {
        let mut out = vec![Kind::Lobby as u8];
        let mut w = Writer(&mut out);
        self.compat.write(&mut w);
        w.put(&self.revision);
        let probe = self.legacy_join_probe();
        w.put(&(self.ready && !probe));
        w.put(&self.stamp);
        if probe {
            let mut initial = self.mine.clone();
            if saito_match::capabilities::for_game(&initial.game).legacy_cut_in {
                initial.cut_in_enabled = true;
            }
            initial.real_op_auto_charge = false;
            w.bytes(&initial.to_bytes(&self.content));
        } else {
            w.bytes(&self.mine.to_bytes(&self.content));
        }
        w.put(&self.name);
        // The round trip: this peer's clock, and the other's latest said
        // back with how long it was held here.
        w.put(&self.clock(now));
        w.put(&self.their_clock.is_some());
        if let Some((clock, at)) = self.their_clock {
            w.put(&clock);
            w.put(&(now.duration_since(at).as_millis() as u32));
        }
        let my_modern = self.my_modern_active();
        let my_auto_charge = !probe && self.my_auto_charge_active();
        if my_modern || my_auto_charge {
            w.put(&my_modern);
            if my_auto_charge {
                w.put(&true);
            }
        }
        out
    }

    /// This peer's commitment to the agreed settings (the other's lobby at
    /// `theirs`): its Reveal (the revisions it is of, the nonce and its
    /// side), and its Hello.
    fn commit(&self, theirs: u32) -> Committed {
        let hash = self.mine.hash(&self.content);
        let mut reveal = vec![Kind::Reveal as u8];
        let mut w = Writer(&mut reveal);
        w.put(&self.revision);
        w.put(&theirs);
        w.put(&self.nonce);
        w.bytes(&saito_match::binary::side_bytes(&self.content, &self.side));
        let mut hello = vec![Kind::Hello as u8];
        let mut w = Writer(&mut hello);
        self.compat.write(&mut w);
        w.put(&self.revision);
        w.put(&theirs);
        w.put(&self.mine.first_to());
        w.bytes(&commitment(&hash, &reveal[1..]));
        Committed { settings: self.mine.clone(), hash, revisions: (self.revision, theirs), hello, reveal }
    }

    /// The match, from the other's Reveal (its bytes): checked against its
    /// commitment, its side read and checked; the seed from both nonces.
    fn agree(&self, c: &Committed, theirs: &[u8; 32], reveal: &[u8]) -> Result<Agreement, Failure> {
        let failed = |reason: Reason, detail: String| Failure { reason, detail };
        if commitment(&c.hash, reveal) != *theirs {
            return Err(failed(Reason::Protocol, "the other side's Reveal doesn't match its commitment".into()));
        }
        let mut r = Reader::new(reveal);
        let bad = |e: std::io::Error| failed(Reason::Protocol, format!("the other side's Reveal doesn't decode ({e})"));
        let _revisions: (u32, u32) = (r.get().map_err(bad)?, r.get().map_err(bad)?);
        let nonce: u64 = r.get().map_err(bad)?;
        let side_bytes = r.bytes().map_err(bad)?;
        r.finish().map_err(bad)?;
        let side = saito_match::binary::read_side(&self.content, side_bytes).map_err(|e| failed(Reason::Protocol, format!("the other player's side doesn't decode ({e})")))?;
        if c.settings.random_battle.is_none() {
            // Their build, checked as this peer checks its own player's: under
            // the agreed ruleset, by a build's check.
            let problems = c.settings.checked(&self.content, &self.rulesets, &side).problems;
            if !problems.is_empty() {
                let said: Vec<&str> = problems.iter().map(|p| p.text.as_str()).collect();
                let detail = format!("the other player's side breaks the rules: {}", said.join("; "));
                return Err(failed(Reason::TheirBuild { problems }, detail));
            }
            if side.folder(&self.content).saved().is_none() {
                return Err(failed(Reason::TheirBuild { problems: Vec::new() }, "the other player's folder isn't whole".into()));
            }
            // (This peer's own player can't be ready with a build that breaks a
            // rule: a match isn't made of one, whatever let it this far.)
            if !self.problems.is_empty() {
                let said: Vec<&str> = self.problems.iter().map(|p| p.text.as_str()).collect();
                return Err(failed(Reason::YourBuild { problems: self.problems.clone() }, format!("this player's side breaks the rules: {}", said.join("; "))));
            }
        }
        let me = self.compat.role.side();
        let (host, join) = if me == 0 { (self.nonce, nonce) } else { (nonce, self.nonce) };
        let seed = seed(host, join);
        let sides = if me == 0 { [self.side.clone(), side] } else { [side, self.side.clone()] };
        let my_auto_charge = self.my_auto_charge_active() && c.settings.real_op_auto_charge;
        let their_auto_charge = self.their_auto_charge_active() && c.settings.real_op_auto_charge;
        let auto_charge_players = if me == 0 { [my_auto_charge, their_auto_charge] } else { [their_auto_charge, my_auto_charge] };
        let (set, m) = crate::netplay::netplay_setup_with_auto_charge(&self.content, seed, &c.settings, sides, auto_charge_players)
            .map_err(|why| failed(Reason::Protocol, why))?;
        let their_name = self.their_name().unwrap_or("").to_string();
        let names = if me == 0 { [self.name.clone(), their_name] } else { [their_name, self.name.clone()] };
        let my_modern = self.my_modern && c.settings.modern_mode;
        let their_modern = self.their_modern_active() && c.settings.modern_mode;
        let modern_players = if me == 0 { [my_modern, their_modern] } else { [their_modern, my_modern] };
        // (The sides as the match plays them: the match's own.)
        Ok(Agreement { settings: c.settings.clone(), seed, sides: m.sides.clone(), side: me, set, m, names, answer: c.reveal.clone(), prep_answer: None, modern_players })
    }
}

/// The lobby revisions a Reveal (its bytes, without its kind byte) says it
/// is of: its sender's, then the other peer's.
fn revealed_for(reveal: &[u8]) -> Option<(u32, u32)> {
    let mut r = Reader::new(reveal);
    Some((r.get().ok()?, r.get().ok()?))
}

/// A commitment: SHA-256 of the agreed settings' hash and the Reveal's
/// bytes as sent (without its kind byte).
fn commitment(settings: &[u8; 32], reveal: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(settings);
    h.update(reveal);
    h.finalize().into()
}

/// The match's seed from both peers' nonces (the host's, the joiner's).
pub fn seed(host: u64, join: u64) -> u32 {
    SplitMix64::new(SplitMix64::new(host).next_u64() ^ join).next_u64() as u32
}

/// The nonces a peer reveals, one after another: SHA-256 of its entropy and
/// how many came before. One revealed says nothing of the next, so the other
/// peer can't pick its own nonce, before it commits, to make the seed it
/// wants (a SplitMix64's next output follows from its last). The entropy
/// must be secret too, and so random (the system's), not the clock's.
struct Nonces {
    entropy: u64,
    count: u64,
}

impl Nonces {
    fn next_u64(&mut self) -> u64 {
        let mut h = Sha256::new();
        h.update(b"saito lobby nonce");
        h.update(self.entropy.to_le_bytes());
        h.update(self.count.to_le_bytes());
        self.count += 1;
        u64::from_le_bytes(h.finalize()[..8].try_into().expect("eight bytes"))
    }
}

/// Two peers' lobbies agreeing a match in memory, for tests: what each says
/// reaches the other, in order.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// Poll both lobbies at `now`, each taking what the other said, up to
    /// `rounds` times or until neither is still agreeing; `tamper` may
    /// change what goes from one to the other (by the sender's side; a
    /// datagram it empties is lost).
    pub fn run(lobbies: &mut [Lobby; 2], now: Instant, rounds: usize, tamper: &mut dyn FnMut(usize, &mut Vec<u8>)) {
        for _ in 0..rounds {
            for from in 0..2 {
                let _ = lobbies[from].poll(now);
                for mut d in lobbies[from].outgoing() {
                    tamper(from, &mut d);
                    lobbies[1 - from].receive(now, &d);
                }
            }
            if lobbies.iter_mut().all(|l| !matches!(l.poll(now), Status::Pending)) {
                break;
            }
        }
        // (What the last polls said reaches the other: a refusal, say.)
        for from in 0..2 {
            for mut d in lobbies[from].outgoing() {
                tamper(from, &mut d);
                lobbies[1 - from].receive(now, &d);
            }
        }
    }

    /// Two peers holding these settings with these sides (by side: the
    /// host's, then the joiner's), both ready.
    pub fn pair(content: &Arc<Content>, settings: [Settings; 2], sides: [Side; 2]) -> [Lobby; 2] {
        let [s0, s1] = settings;
        let [d0, d1] = sides;
        let rulesets = saito_match::testing::rulesets(content.game());
        let mut lobbies = [
            Lobby::new(Role::Host, content, rulesets.clone(), s0, d0, 0x1111, Duration::from_secs(10)),
            Lobby::new(Role::Join, content, rulesets, s1, d1, 0x2222, Duration::from_secs(10)),
        ];
        for l in &mut lobbies {
            l.set_ready(true);
        }
        lobbies
    }

    /// Both peers have loaded, and say so: the match starts on both.
    pub fn load(lobbies: &mut [Lobby; 2], now: Instant) {
        for l in lobbies.iter_mut() {
            assert!(matches!(l.poll(now), Status::Loading(_)), "not agreed, local problems = {:?}", l.problems());
            l.set_loaded();
        }
        run(lobbies, now, 4, &mut |_, _| {});
    }

    /// The match a lobby starts.
    pub fn started(lobby: &mut Lobby, now: Instant) -> Agreement {
        match lobby.poll(now) {
            Status::Start(a) => a.clone(),
            Status::Failed(failure) => panic!("{}", failure.detail),
            Status::Playing => panic!("its channel is out"),
            Status::Loading(_) => panic!("not loaded"),
            Status::RandomPrep(_) => panic!("still in random prep"),
            Status::Pending => panic!("not agreed"),
        }
    }

    /// What both agreed, by side, from these settings (both holding them)
    /// and sides, once both have loaded.
    pub fn agree(content: &Arc<Content>, settings: &Settings, sides: [Side; 2]) -> [Agreement; 2] {
        let now = Instant::now();
        let mut lobbies = pair(content, [settings.clone(), settings.clone()], sides);
        run(&mut lobbies, now, 20, &mut |_, _| {});
        load(&mut lobbies, now);
        lobbies.map(|mut l| started(&mut l, now))
    }
}

#[cfg(test)]
mod tests;
