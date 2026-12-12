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

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use web_time::Instant;

use saito_battle::content::{Content, ContentHash};
use saito_match::build::Checked;
use saito_match::check::Problem;
use saito_match::ruleset::{Name as RulesetName, Ruleset, Rulesets};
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
    /// EXE2 screen-dimming Cut-In rule (`false` = Original EXE2 without Cut-In, `true` = Cut-In enabled).
    pub cut_in_enabled: bool,
    /// EXE2 Prism splash mercy-flashing rule (`false` = Original GBA no flash, `true` = Legacy Collection PvP flashing).
    pub prism_flash: bool,
    /// EXE2 Balloon 999 rule (`false` = Off, `true` = SonicBoom lingers on AquaBall/ElecBall/HeatBall only to stack 999).
    pub balloon_999: bool,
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

/// A part of a round as the lobby names it: its name, or none (from the
/// seed).
fn put_name(w: &mut Writer, name: Option<&str>) {
    w.put(&name.unwrap_or("").to_string());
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
            cut_in_enabled: false,
            prism_flash: false,
            balloon_999: false,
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
            cut_in_enabled: m.cut_in_enabled,
            prism_flash: m.prism_flash,
            balloon_999: m.balloon_999,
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

    /// The settings as the lobby carries them: the game; whether setups are
    /// open; the custom screen's time limit (seconds, 0 for none); the ruleset (not its name, which stays with the player: one
    /// version per build; then each category it holds anything back of, by its fact's name, with the names of what it
    /// doesn't allow; then each category it holds anything back of per record, by its fact's name, with each key's
    /// name and the names of what it doesn't allow for that key's records); whether a background left to the seed is
    /// the pool's;
    /// the round wins the set is first to (`n`, a byte), then each of its
    /// `2n − 1` rounds' stage and background by name (empty: from the seed;
    /// another game's background with its game, `exe4:acdc-area`).
    pub fn to_bytes(&self, content: &Content) -> Vec<u8> {
        let mut out = Vec::new();
        let mut w = Writer(&mut out);
        w.put(&self.game);
        w.put(&self.open_setups);
        w.put(&self.custom_screen_time.unwrap_or(0));
        w.put(&self.ruleset.one_per_build);
        let banned = self.ruleset.banned_names(content);
        w.uvarint(banned.len() as u64);
        for (fact, names) in &banned {
            w.put(fact);
            w.uvarint(names.len() as u64);
            for n in names {
                w.put(n);
            }
        }
        let banned_by = self.ruleset.banned_by_names(content);
        w.uvarint(banned_by.len() as u64);
        for (fact, keys) in &banned_by {
            w.put(fact);
            w.uvarint(keys.len() as u64);
            for (key, names) in keys {
                w.put(key);
                w.uvarint(names.len() as u64);
                for n in names {
                    w.put(n);
                }
            }
        }
        w.put(&(self.backgrounds as u8));
        w.put(&self.first_to());
        for r in &self.rounds {
            put_name(&mut w, r.stage.map(|s| saito_match::ids::local(&content.defs.stage(s).key)));
            put_name(&mut w, r.background.as_deref());
        }
        if let Some(rank) = self.random_battle {
            w.put(&rank.as_u8());
        }
        if self.abd_mode != saito_match::AbdMode::Original {
            w.put(&(0x10 | self.abd_mode.as_u8()));
        }
        if let Some(cap) = self.abd_chip_cap
            && saito_match::abd_mode::chip_cap_allowed(&self.game, Some(cap))
        {
            w.put(&(0x50 | (cap & 0x0F)));
        }
        if !self.cs_prob_fix.is_empty() {
            w.put(&0x20u8);
            w.put(&self.cs_prob_fix.bits());
        }
        let caps = saito_match::capabilities::for_game(&self.game);
        if self.all_guard_disabled && caps.all_guard_toggle {
            w.put(&0x40u8);
        }
        if self.dark_cut_in_fix && caps.dark_cut_in_fix {
            w.put(&0x41u8);
        }
        if self.cut_in_enabled && caps.cut_in_toggle {
            w.put(&0x4Bu8);
        }
        if self.prism_flash && caps.prism_flash_toggle {
            w.put(&0x4Du8);
        }
        if self.balloon_999 && caps.balloon_999_toggle {
            w.put(&0x4Eu8);
        }
        if !self.sun_enabled && caps.ds_sun_toggle {
            w.put(&0x43u8);
        }
        if self.ds_shout_max_only && caps.ds_shout_toggle {
            w.put(&0x44u8);
        }
        if self.dimming_counter != saito_match::DimmingCounterMode::TimingGuard && caps.dimming_counter_toggle {
            w.put(&0x45u8);
            w.put(&self.dimming_counter.as_u8());
        }
        if self.stage_weight_class != saito_match::StageWeightClass::TriBattle && caps.stage_weight_class {
            w.put(&0x49u8);
            w.put(&self.stage_weight_class.as_u8());
        }
        if self.tournament_intro != saito_battle::setup::TournamentIntroMode::Off {
            w.put(&0x4Au8);
            w.put(&self.tournament_intro.as_u8());
        }
        if self.modern_mode {
            w.put(&0x4Cu8);
        }
        if !self.ruleset.limits.is_empty() {
            w.put(&0x30u8);
            let l = &self.ruleset.limits;
            let mut mask = 0u16;
            let fields: [Option<u32>; 16] = [
                l.standard_copies,
                l.mb_tier_copies[0],
                l.mb_tier_copies[1],
                l.mb_tier_copies[2],
                l.mb_tier_copies[3],
                l.mb_tier_copies[4],
                l.mega_copies,
                l.mega_total,
                l.giga_copies,
                l.giga_total,
                l.patch_card_mb,
                l.star_total,
                l.regular_mb,
                l.tag_mb,
                l.dark_copies,
                l.dark_total,
            ];
            for (bit, val) in fields.iter().enumerate() {
                if val.is_some() {
                    mask |= 1u16 << bit;
                }
            }
            w.put(&mask);
            for val in fields.into_iter().flatten() {
                w.uvarint(val as u64);
            }
        }
        if self.ruleset.allow_ds {
            w.put(&0x42u8);
        }
        if self.ruleset.foldrbak_once && caps.foldrbak_once_toggle {
            w.put(&0x46u8);
        }
        if self.ruleset.pa_limit != saito_battle::setup::PaLimit::Default && caps.pa_limit_toggle {
            w.put(&0x47u8);
            w.put(&self.ruleset.pa_limit.as_u8());
        }
        let exclusive = self.ruleset.exclusive_names(content);
        if !exclusive.is_empty() {
            w.put(&0x48u8);
            w.uvarint(exclusive.len() as u64);
            for (fact, groups) in &exclusive {
                w.put(fact);
                w.uvarint(groups.len() as u64);
                for group in groups {
                    w.uvarint(group.len() as u64);
                    for n in group {
                        w.put(n);
                    }
                }
            }
        }
        out
    }

    /// Settings from the lobby's bytes, on `content` and its game's
    /// `rulesets`: refused, with why, where their set is first to none or
    /// more than [`saito_match::MAX_FIRST_TO`], they name a stage or a
    /// background the content hasn't, a round a match of the game can't be
    /// fought on, a custom screen time limit a match can't have, a ruleset's
    /// category or item the game hasn't, or a game other than the content's.
    pub fn from_bytes(content: &Content, rulesets: &Rulesets, bytes: &[u8]) -> Result<Settings, String> {
        let bad = |e: std::io::Error| format!("the settings don't decode ({e})");
        let mut r = Reader::new(bytes);
        let game: String = r.get().map_err(bad)?;
        let open_setups: bool = r.get().map_err(bad)?;
        let custom_screen_time = Some(r.get::<u16>().map_err(bad)?).filter(|&s| s != 0);
        if let Some(problem) = saito_match::check_custom_screen_time(custom_screen_time) {
            return Err(problem);
        }
        let one_per_build: bool = r.get().map_err(bad)?;
        let count = r.uvarint().map_err(bad)?;
        let mut banned = Vec::new();
        for _ in 0..count.min(256) {
            let fact: String = r.get().map_err(bad)?;
            let n = r.uvarint().map_err(bad)?;
            let names = (0..n.min(4096)).map(|_| r.get::<String>().map_err(bad)).collect::<Result<Vec<_>, _>>()?;
            banned.push((fact, names));
        }
        let count = r.uvarint().map_err(bad)?;
        let mut banned_by = Vec::new();
        for _ in 0..count.min(256) {
            let fact: String = r.get().map_err(bad)?;
            let keys = r.uvarint().map_err(bad)?;
            let mut of = Vec::new();
            for _ in 0..keys.min(4096) {
                let key: String = r.get().map_err(bad)?;
                let n = r.uvarint().map_err(bad)?;
                let names = (0..n.min(4096)).map(|_| r.get::<String>().map_err(bad)).collect::<Result<Vec<_>, _>>()?;
                of.push((key, names));
            }
            banned_by.push((fact, of));
        }
        let backgrounds = match r.get::<u8>().map_err(bad)? {
            0 => BackgroundPick::Game,
            1 => BackgroundPick::Pool,
            2 => BackgroundPick::GamePool,
            n => return Err(format!("the settings' backgrounds are drawn by an unknown pick ({n})")),
        };
        let first_to: u8 = r.get().map_err(bad)?;
        if first_to == 0 || first_to > saito_match::MAX_FIRST_TO {
            return Err(format!("first to {first_to}: a set is first to 1 to {}", saito_match::MAX_FIRST_TO));
        }
        let count = saito_match::rounds_for(first_to);
        let mut rounds = Vec::with_capacity(count);
        for i in 0..count {
            let stage: String = r.get().map_err(bad)?;
            let background: String = r.get().map_err(bad)?;
            let stage = match stage.as_str() {
                "" => None,
                name => Some(saito_match::ids::stage(content, &game, name).ok_or_else(|| format!("round {}: no stage {name} in {game}", i + 1))?),
            };
            let background = match background.as_str() {
                "" => None,
                name => {
                    let place = if name.contains(':') { "the background pool".to_string() } else { format!("{game}'s pack") };
                    saito_match::background(content, &game, name).ok_or_else(|| format!("round {}: no background {name} in {place}", i + 1))?;
                    Some(name.to_string())
                }
            };
            rounds.push(RoundSettings { stage, background });
        }
        let mut random_battle = None;
        let mut abd_mode = saito_match::AbdMode::Original;
        let mut abd_chip_cap = None;
        let mut cs_prob_fix = saito_match::CsProbFix::NONE;
        let mut all_guard_disabled = false;
        let mut dark_cut_in_fix = false;
        let mut cut_in_enabled = false;
        let mut prism_flash = false;
        let mut balloon_999 = false;
        let mut dimming_counter = saito_match::DimmingCounterMode::TimingGuard;
        let mut stage_weight_class = saito_match::StageWeightClass::TriBattle;
        let mut sun_enabled = true;
        let mut ds_shout_max_only = false;
        let mut tournament_intro = saito_battle::setup::TournamentIntroMode::Off;
        let mut modern_mode = false;
        let mut allow_ds = false;
        let mut foldrbak_once = false;
        let mut pa_limit = saito_battle::setup::PaLimit::Default;
        let mut exclusive_names: Vec<(String, Vec<Vec<String>>)> = Vec::new();
        let mut custom_limits = saito_match::ruleset::Limits::default();
        while !r.is_empty() {
            let v: u8 = r.get().map_err(bad)?;
            if v == 0 {
                // legacy explicit None
            } else if v & 0xF0 == 0x10 {
                let mode = saito_match::AbdMode::from_u8(v & 0x0F)
                    .ok_or_else(|| format!("dark soul ai: unknown mode ({})", v & 0x0F))?;
                if !mode.allowed_for(&game) {
                    return Err(format!("dark soul ai mode is not supported for {game}"));
                }
                abd_mode = mode;
            } else if v == 0x20 {
                let bits: u16 = r.get().map_err(bad)?;
                let fix = saito_match::CsProbFix::from_bits(bits);
                if !fix.allowed_for(&game) {
                    return Err(format!("cs prob fix ({bits:#06x}) is not supported for {game}"));
                }
                cs_prob_fix = fix;
            } else if v == 0x30 {
                let mask: u16 = r.get().map_err(bad)?;
                let mut read_opt = |bit: u16| -> Result<Option<u32>, String> {
                    if mask & (1u16 << bit) != 0 {
                        let n = r.uvarint().map_err(bad)?;
                        u32::try_from(n).map(Some).map_err(|_| "limit value overflow".to_string())
                    } else {
                        Ok(None)
                    }
                };
                custom_limits = saito_match::ruleset::Limits {
                    standard_copies: read_opt(0)?,
                    mb_tier_copies: [read_opt(1)?, read_opt(2)?, read_opt(3)?, read_opt(4)?, read_opt(5)?],
                    mega_copies: read_opt(6)?,
                    mega_total: read_opt(7)?,
                    giga_copies: read_opt(8)?,
                    giga_total: read_opt(9)?,
                    patch_card_mb: read_opt(10)?,
                    star_total: read_opt(11)?,
                    regular_mb: read_opt(12)?,
                    tag_mb: read_opt(13)?,
                    dark_copies: read_opt(14)?,
                    dark_total: read_opt(15)?,
                };
            } else if v == 0x40 {
                if !saito_match::capabilities::for_game(&game).all_guard_toggle {
                    return Err(format!("all guard option is not supported for {game}"));
                }
                all_guard_disabled = true;
            } else if v == 0x41 {
                if !saito_match::capabilities::for_game(&game).dark_cut_in_fix {
                    return Err(format!("dark cut-in option is not supported for {game}"));
                }
                dark_cut_in_fix = true;
            } else if v == 0x4B {
                if !saito_match::capabilities::for_game(&game).cut_in_toggle {
                    return Err(format!("cut-in option is not supported for {game}"));
                }
                cut_in_enabled = true;
            } else if v == 0x4D {
                if !saito_match::capabilities::for_game(&game).prism_flash_toggle {
                    return Err(format!("prism flash option is not supported for {game}"));
                }
                prism_flash = true;
            } else if v == 0x4E {
                if !saito_match::capabilities::for_game(&game).balloon_999_toggle {
                    return Err(format!("balloon 999 option is not supported for {game}"));
                }
                balloon_999 = true;
            } else if v & 0xF0 == 0x50 {
                let cap = v & 0x0F;
                if !saito_match::abd_mode::chip_cap_allowed(&game, Some(cap)) {
                    return Err(format!("abd chip cap ({cap}) is not supported for {game}"));
                }
                abd_chip_cap = Some(cap);
            } else if v == 0x42 {
                if !rulesets.legality.has_ds_only() {
                    return Err(format!("5DS option is not supported for {game}"));
                }
                allow_ds = true;
            } else if v == 0x43 {
                if !saito_match::capabilities::for_game(&game).ds_sun_toggle {
                    return Err(format!("sun option is not supported for {game}"));
                }
                sun_enabled = false;
            } else if v == 0x44 {
                if !saito_match::capabilities::for_game(&game).ds_shout_toggle {
                    return Err(format!("ds shout max option is not supported for {game}"));
                }
                ds_shout_max_only = true;
            } else if v == 0x45 {
                if !saito_match::capabilities::for_game(&game).dimming_counter_toggle {
                    return Err(format!("dimming counter option is not supported for {game}"));
                }
                let raw: u8 = r.get().map_err(bad)?;
                dimming_counter = saito_match::DimmingCounterMode::from_u8(raw)
                    .ok_or_else(|| format!("dimming counter: unknown mode ({raw})"))?;
            } else if v == 0x49 {
                if !saito_match::capabilities::for_game(&game).stage_weight_class {
                    return Err(format!("stage weight class option is not supported for {game}"));
                }
                let raw: u8 = r.get().map_err(bad)?;
                stage_weight_class = saito_match::StageWeightClass::from_u8(raw)
                    .ok_or_else(|| format!("stage weight class: unknown mode ({raw})"))?;
            } else if v == 0x4A {
                let raw: u8 = r.get().map_err(bad)?;
                tournament_intro = saito_battle::setup::TournamentIntroMode::from_u8(raw)
                    .ok_or_else(|| format!("tournament intro: unknown mode ({raw})"))?;
            } else if v == 0x4C {
                modern_mode = true;
            } else if v == 0x46 {
                if !saito_match::capabilities::for_game(&game).foldrbak_once_toggle {
                    return Err(format!("foldrbak once option is not supported for {game}"));
                }
                foldrbak_once = true;
            } else if v == 0x47 {
                if !saito_match::capabilities::for_game(&game).pa_limit_toggle {
                    return Err(format!("pa limit option is not supported for {game}"));
                }
                let raw: u8 = r.get().map_err(bad)?;
                pa_limit = saito_battle::setup::PaLimit::from_u8(raw)
                    .ok_or_else(|| format!("pa limit: unknown mode ({raw})"))?;
            } else if v == 0x48 {
                let fact_count = r.uvarint().map_err(bad)?;
                for _ in 0..fact_count.min(256) {
                    let fact: String = r.get().map_err(bad)?;
                    let g_count = r.uvarint().map_err(bad)?;
                    let mut groups = Vec::new();
                    for _ in 0..g_count.min(256) {
                        let n = r.uvarint().map_err(bad)?;
                        let names = (0..n.min(256)).map(|_| r.get::<String>().map_err(bad)).collect::<Result<Vec<_>, _>>()?;
                        groups.push(names);
                    }
                    exclusive_names.push((fact, groups));
                }
            } else {
                let rank = saito_match::RandomRank::from_u8(v)
                    .ok_or_else(|| format!("random battle: unknown rank ({v})"))?;
                if !saito_match::random_battle::supported(&game) {
                    return Err(format!("random battle is not supported for {game}"));
                }
                random_battle = Some(rank);
            }
        }
        r.finish().map_err(bad)?;
        if content.game() != game || rulesets.game() != game {
            return Err(format!("a match of {game}, and this side has {}'s content", content.game()));
        }
        // (Named as this side names its rules: a preset's, else the other player's.)
        let mut parsed_ruleset = Ruleset::of_names(rulesets, content, RulesetName::Theirs, one_per_build, &banned, &banned_by)?;
        parsed_ruleset.apply_exclusive_names(rulesets, content, &exclusive_names)?;
        parsed_ruleset.limits = custom_limits;
        parsed_ruleset.allow_ds = allow_ds;
        parsed_ruleset.foldrbak_once = foldrbak_once;
        parsed_ruleset.pa_limit = pa_limit;
        let ruleset = rulesets.named_here(parsed_ruleset);
        // (The rounds as a match's checks hold them: a stage stated is a
        // link battle's, and one left is the rules' to pick.)
        if let Some(problem) = saito_match::check::check_rounds(content, &game, &rounds).into_iter().next() {
            return Err(problem);
        }
        Ok(Settings { game, rounds, backgrounds, ruleset, open_setups, custom_screen_time, random_battle, abd_mode, abd_chip_cap, cs_prob_fix, all_guard_disabled, dark_cut_in_fix, cut_in_enabled, prism_flash, balloon_999, dimming_counter, stage_weight_class, sun_enabled, ds_shout_max_only, tournament_intro, modern_mode })
    }

    /// The settings' hash, of their bytes.
    pub fn hash(&self, content: &Content) -> [u8; 32] {
        Sha256::digest(self.to_bytes(content)).into()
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

    /// Change whether EXE2 screen-dimming Cut-In is enabled (`false` = Original, `true` = Cut-In), the host alone.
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
        if self.compat.role == Role::Join && (stamp > self.stamp || settings != self.mine) {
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
        self.theirs = Some(Theirs { revision, stamp, settings, ready, name: player_name(&name), modern_active });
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

    fn lobby_datagram(&self, now: Instant) -> Vec<u8> {
        let mut out = vec![Kind::Lobby as u8];
        let mut w = Writer(&mut out);
        self.compat.write(&mut w);
        w.put(&self.revision);
        w.put(&self.ready);
        w.put(&self.stamp);
        w.bytes(&self.mine.to_bytes(&self.content));
        w.put(&self.name);
        // The round trip: this peer's clock, and the other's latest said
        // back with how long it was held here.
        w.put(&self.clock(now));
        w.put(&self.their_clock.is_some());
        if let Some((clock, at)) = self.their_clock {
            w.put(&clock);
            w.put(&(now.duration_since(at).as_millis() as u32));
        }
        if self.my_modern_active() {
            w.put(&true);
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
        let (set, m) = crate::netplay::netplay_setup(&self.content, seed, &c.settings, sides).map_err(|why| failed(Reason::Protocol, why))?;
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
mod tests {
    use super::testing::{agree, load, pair, run, started};
    use super::*;
    use crate::connection::Quality;
    use saito_match::{Picks, TRIPLE_BATTLE};

    fn side(content: &Arc<Content>, seed: u32) -> Side {
        Side::picked(content, content.game(), &mut Picks::new(seed)).unwrap()
    }

    /// A side of another navi than the game's own, with its own folder.
    fn elecman(content: &Arc<Content>) -> Side {
        let elecman = saito_match::ids::navi(content, "exe6", "elecman").unwrap();
        let mut other = side(content, 5);
        other.set_navi(content, elecman).unwrap();
        other.set_level(content, Some(10)).unwrap();
        // (A link navi has no Crosses.)
        other.set_fact(content, "crosses", &[]).unwrap();
        assert_eq!(saito_match::check::check_side_alone(content, "exe6", &other), Vec::<String>::new());
        other
    }

    /// EXE6's settings of a set first to `wins`, under an open ruleset that
    /// holds nothing back: the random sides and Link Navis these tests bring
    /// may hold both versions' Crosses or non-MegaMan navis.
    fn settings(wins: u8) -> Settings {
        Settings::new("exe6", wins, Ruleset::open(RulesetName::Theirs))
    }

    /// A new EXE6 build of `version`: one version's things alone, so it plays
    /// under Standard.
    fn built(content: &Arc<Content>, version: &str) -> Side {
        saito_match::build::Builds::of(content, "exe6").unwrap().new_build(content, version).unwrap()
    }

    /// EXE6's rulesets.
    fn rulesets() -> Arc<Rulesets> {
        saito_match::testing::rulesets("exe6")
    }

    /// EXE6's Standard ruleset: everything allowed, one version per build.
    fn standard() -> Ruleset {
        rulesets().first().clone()
    }

    /// `s` with its setups open.
    fn open(s: Settings) -> Settings {
        Settings { open_setups: true, ..s }
    }

    /// Why a lobby failed.
    fn failed(lobby: &mut Lobby, now: Instant) -> Failure {
        match lobby.poll(now) {
            Status::Failed(failure) => failure.clone(),
            _ => panic!("the lobby hasn't failed"),
        }
    }

    /// Peers whose content's hashes differ, each waiting on it, neither fail: each takes nothing of the other's
    /// lobby and tells its host the other's hash, nothing on the wire but what each says always. The one that
    /// takes the other's content agrees with it; a refusal ends both, as other content always did.
    #[test]
    fn peers_wait_on_each_others_content() {
        let content = saito_match::testing::exe6_content();
        let s = settings(TRIPLE_BATTLE);
        let now = Instant::now();
        let fresh = || {
            let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 1), side(&content, 2)]);
            for l in lobbies.iter_mut() {
                l.wait_on_content(true);
            }
            // (The joiner's content says another hash: another revision of the game's.)
            lobbies[1].compat.content = ContentHash(lobbies[1].compat.content.0 ^ 1);
            lobbies
        };
        let mut lobbies = fresh();
        run(&mut lobbies, now, 10, &mut |_, _| {});
        let [mine, theirs] = [lobbies[0].compat.content, lobbies[1].compat.content];
        assert!(matches!(lobbies[0].poll(now), Status::Pending) && matches!(lobbies[1].poll(now), Status::Pending), "nobody fails, nothing is agreed");
        assert_eq!((lobbies[0].their_content(), lobbies[1].their_content()), (Some(theirs), Some(mine)));
        assert!(!lobbies[0].their_present() && !lobbies[1].their_present(), "nothing of the other's lobby is taken");
        // The joiner takes the host's content (here, as it is): both agree once both are ready.
        let rulesets = saito_match::testing::rulesets("exe6");
        lobbies[1].replace_content(&content, rulesets, side(&content, 2));
        assert!(!lobbies[1].ready(), "a player isn't ready on content they weren't ready on");
        lobbies[1].set_ready(true);
        run(&mut lobbies, now, 20, &mut |_, _| {});
        assert_eq!((lobbies[0].their_content(), lobbies[1].their_content()), (None, None));
        assert!(matches!(lobbies[0].poll(now), Status::Loading(_)) && matches!(lobbies[1].poll(now), Status::Loading(_)), "agreed");
        // A refusal for the content: both fail, as with other content always.
        let mut lobbies = fresh();
        run(&mut lobbies, now, 4, &mut |_, _| {});
        lobbies[1].refuse_content("the other side's content can't be had");
        run(&mut lobbies, now, 4, &mut |_, _| {});
        let [h, j] = [0, 1].map(|i| failed(&mut lobbies[i], now));
        assert_eq!(j.reason, Reason::DifferentContent);
        assert!(h.reason == Reason::DifferentContent && h.detail.contains("can't be had"), "{h:?}");
    }

    /// Peers whose background pools differ (their content's hash the same), each waiting on content, neither
    /// fail: each takes nothing of the other's lobby and tells its host the other's pool. A host that took every
    /// game's newest content and changed nothing waits for the other, and isn't told that pool again; the other,
    /// its game loaded again on the newest content, plays the same pool, and the two agree. A host that couldn't
    /// have something refuses for it once the pools still differ, both sides told the content differs and why.
    #[test]
    fn peers_wait_on_each_others_backgrounds() {
        let content = saito_match::testing::exe6_content();
        let s = settings(TRIPLE_BATTLE);
        let now = Instant::now();
        let fresh = || {
            let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 1), side(&content, 2)]);
            for l in lobbies.iter_mut() {
                l.wait_on_content(true);
            }
            // (The joiner's pool is another: another game's revision of its content.)
            lobbies[1].compat.backgrounds ^= 1;
            lobbies
        };
        let mut lobbies = fresh();
        run(&mut lobbies, now, 10, &mut |_, _| {});
        let [mine, theirs] = [lobbies[0].compat.backgrounds, lobbies[1].compat.backgrounds];
        assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)), "nobody fails, nothing is agreed");
        assert_eq!((lobbies[0].their_backgrounds(), lobbies[1].their_backgrounds()), (Some(theirs), Some(mine)));
        assert_eq!((lobbies[0].their_content(), lobbies[1].their_content()), (None, None));
        assert!(!lobbies[0].their_present() && !lobbies[1].their_present(), "nothing of the other's lobby is taken");
        // The host has every game's newest content already: nothing changes, and it waits for the joiner.
        lobbies[0].updated_backgrounds(theirs, None);
        run(&mut lobbies, now, 10, &mut |_, _| {});
        assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)), "the host waits, refusing nobody");
        assert_eq!((lobbies[0].their_backgrounds(), lobbies[1].their_backgrounds()), (None, Some(mine)));
        // The joiner takes it: its game, loaded again on it, plays the host's pool; both agree once both are ready.
        lobbies[1].replace_content(&content, rulesets(), side(&content, 2));
        lobbies[1].updated_backgrounds(mine, None);
        assert!(!lobbies[1].ready(), "a player isn't ready on content they weren't ready on");
        lobbies[1].set_ready(true);
        run(&mut lobbies, now, 20, &mut |_, _| {});
        assert_eq!((lobbies[0].their_backgrounds(), lobbies[1].their_backgrounds()), (None, None));
        assert!(matches!(lobbies[0].poll(now), Status::Loading(_)) && matches!(lobbies[1].poll(now), Status::Loading(_)), "agreed");
        // A pool of theirs that changes, and still differs, is told again: their content was taken anew.
        let mut lobbies = fresh();
        run(&mut lobbies, now, 4, &mut |_, _| {});
        lobbies[0].updated_backgrounds(theirs, None);
        lobbies[1].compat.backgrounds ^= 2;
        lobbies[1].change(true);
        run(&mut lobbies, now, 4, &mut |_, _| {});
        assert_eq!(lobbies[0].their_backgrounds(), Some(lobbies[1].compat.backgrounds));
        // A host that couldn't have something: refused for it, both sides told.
        let mut lobbies = fresh();
        run(&mut lobbies, now, 4, &mut |_, _| {});
        lobbies[1].updated_backgrounds(mine, Some("exe5's newest content couldn't be downloaded (no connection)".into()));
        lobbies[0].change(true);
        run(&mut lobbies, now, 4, &mut |_, _| {});
        let [h, j] = [0, 1].map(|i| failed(&mut lobbies[i], now));
        assert!(j.reason == Reason::DifferentContent && j.detail.starts_with("can't play: the other side has other backgrounds"), "{j:?}");
        assert!(j.detail.ends_with("this side couldn't take every game's newest content: exe5's newest content couldn't be downloaded (no connection)"), "{j:?}");
        assert!(h.reason == Reason::DifferentContent && h.detail.starts_with("the other side refused: can't play:") && h.detail.contains("exe5's newest"), "{h:?}");
    }

    /// Each player's name goes to the other, cut to its length and without
    /// control characters, and the agreement holds both by side; a name
    /// changes nobody's readiness.
    #[test]
    fn names_go_to_the_other_player() {
        let content = saito_match::testing::exe6_content();
        let now = Instant::now();
        let s = settings(TRIPLE_BATTLE);
        let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
        assert!(!lobbies[0].their_present());
        lobbies[0].set_name("  Lan\u{7}\u{1b}[31m ");
        lobbies[1].set_name("Chaud Blaze, of Officials");
        lobbies[1].set_ready(false);
        run(&mut lobbies, now, 3, &mut |_, _| {});
        assert!(lobbies[0].their_present() && lobbies[1].their_present());
        assert_eq!(lobbies[1].their_name(), Some("Lan[31m"));
        assert_eq!(lobbies[0].their_name(), Some("Chaud Blaze, of"));
        assert!(lobbies[0].ready(), "a name changes no readiness");
        lobbies[1].set_ready(true);
        run(&mut lobbies, now, 20, &mut |_, _| {});
        load(&mut lobbies, now);
        let names: Vec<[String; 2]> = lobbies.iter_mut().map(|l| started(l, now).names).collect();
        assert_eq!(names[0], ["Lan[31m".to_string(), "Chaud Blaze, of".to_string()]);
        assert_eq!(names[1], names[0]);
        assert_eq!(player_name("\u{0}\u{0}"), "");
    }

    /// Builds are private: until the Reveal, what a peer sends is the same
    /// whatever build its player brings (its Hello but for the commitment),
    /// and changing the build says nothing. The Reveal then brings the
    /// side, and nothing sent at any point holds a build's name: a side has
    /// none.
    #[test]
    fn nothing_of_a_build_crosses_before_the_reveal() {
        let content = saito_match::testing::exe6_content();
        let now = Instant::now();
        let s = settings(TRIPLE_BATTLE);
        // The host's datagrams by kind, with one build and with another (a
        // different navi, a different folder), everything else the same.
        let said = |host: Side| -> [Vec<Vec<u8>>; 6] {
            let mut lobbies = pair(&content, [s.clone(), s.clone()], [host, side(&content, 4)]);
            lobbies[0].set_name("Lan");
            let mut out: [Vec<Vec<u8>>; 6] = Default::default();
            run(&mut lobbies, now, 20, &mut |from, d| {
                if from == 0 {
                    out[d[0] as usize].push(d.clone());
                }
            });
            assert!(matches!(lobbies[0].poll(now), Status::Loading(_)));
            out
        };
        let megaman = side(&content, 3);
        let (a, b) = (said(megaman.clone()), said(elecman(&content)));
        assert!(!a[Kind::Lobby as usize].is_empty() && !a[Kind::Hello as usize].is_empty() && !a[Kind::Reveal as usize].is_empty());
        assert_eq!(a[Kind::Lobby as usize], b[Kind::Lobby as usize], "the lobby's messages say nothing of the build");
        // (A Hello ends with its commitment, 32 bytes, which is of the
        // Reveal: of the nonce and the side.)
        let open = |hellos: &[Vec<u8>]| -> Vec<Vec<u8>> { hellos.iter().map(|h| h[..h.len() - 32].to_vec()).collect() };
        assert_eq!(open(&a[Kind::Hello as usize]), open(&b[Kind::Hello as usize]));
        assert_ne!(a[Kind::Hello as usize], b[Kind::Hello as usize]);
        assert_ne!(a[Kind::Reveal as usize], b[Kind::Reveal as usize], "the Reveal brings the side");
        // Nothing before the Reveal names a navi, in either.
        for d in a[Kind::Lobby as usize].iter().chain(&a[Kind::Hello as usize]).chain(&b[Kind::Lobby as usize]).chain(&b[Kind::Hello as usize]) {
            let text = String::from_utf8_lossy(d);
            assert!(!text.contains("megaman") && !text.contains("elecman"), "{text}");
        }
        // A player who isn't ready changes their build: nothing is said (the
        // same revision, the same message). One who is ready is no longer,
        // which is all the other sees; the other's own mark stays.
        let mut lobbies = pair(&content, [s.clone(), s.clone()], [megaman, side(&content, 4)]);
        lobbies[0].set_ready(false);
        run(&mut lobbies, now, 3, &mut |_, _| {});
        let before = lobbies[0].lobby_datagram(now);
        lobbies[0].set_side(elecman(&content));
        assert_eq!(lobbies[0].lobby_datagram(now), before);
        lobbies[0].set_ready(true);
        lobbies[0].set_side(side(&content, 9));
        run(&mut lobbies, now, 3, &mut |_, _| {});
        assert!(!lobbies[0].ready() && !lobbies[1].their_ready(), "a new build clears its player's ready");
        assert!(lobbies[1].ready() && lobbies[0].their_ready(), "and not the other's");
        // The side revealed is the one brought last.
        lobbies[0].set_side(elecman(&content));
        lobbies[0].set_ready(true);
        run(&mut lobbies, now, 20, &mut |_, _| {});
        load(&mut lobbies, now);
        for l in &mut lobbies {
            let a = started(l, now);
            assert_eq!(saito_match::ids::local(&content.defs.navi(a.m.sides[0].navi(&content)).key), "elecman");
        }
    }

    /// Settings go by name and read back, open setups and the ruleset with
    /// them (a preset, a player's own with what it holds back by name, one
    /// version per build or mixed), and what the set is first to (one
    /// round's wins, a triple battle's, four's); ones this content can't
    /// play are refused with why.
    #[test]
    fn settings_go_by_name() {
        let content = saito_match::testing::exe6_content();
        let r = rulesets();
        let read = |s: &Settings| Settings::from_bytes(&content, &r, &s.to_bytes(&content));
        let m = saito_match::pick::live(&content, "exe6", 9, None).unwrap();
        let s = Settings::of_match(&m, standard());
        assert_eq!(read(&s).unwrap(), s);
        let shown = open(s.clone());
        assert_eq!(read(&shown).unwrap(), shown);
        assert_ne!(shown.hash(&content), s.hash(&content), "what both commit to says whether setups are open");
        // Every preset reads back, and both commit to which.
        let mut hashes = std::collections::BTreeSet::new();
        for preset in &r.presets {
            let with = Settings { ruleset: preset.clone(), ..s.clone() };
            assert_eq!(read(&with).unwrap(), with);
            hashes.insert(with.hash(&content));
        }
        assert_eq!(hashes.len(), r.presets.len());
        // A player's own, holding back a chip and a card by their names: its
        // name stays with the player, and the other side holds it as theirs.
        let mut own = Ruleset::open(RulesetName::Own("Tournament".into()));
        own.one_per_build = true;
        own.set_allowed("folder", &saito_match::ruleset::Item::of(saito_match::ids::chip(&content, "exe6", "bass").unwrap().0), false);
        own.set_allowed("patch_cards", &saito_match::ruleset::Item::of(saito_match::ids::entry(&content, "exe6", saito_match::facts::PATCH_CARDS, "starman").unwrap().0), false);
        let owned = Settings { ruleset: own.clone(), ..s.clone() };
        let theirs = read(&owned).unwrap();
        assert_eq!(theirs.ruleset.name, RulesetName::Theirs);
        assert!(theirs.ruleset.same_rules(&own));
        assert_eq!(Settings { ruleset: own.clone(), ..theirs.clone() }, owned);
        assert_eq!(theirs.hash(&content), owned.hash(&content), "both commit to the same");
        let bytes = owned.to_bytes(&content);
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("Tournament"), "the name doesn't travel: {text}");
        assert!(text.contains("bass") && text.contains("starman"), "by name: {text}");
        // (A player's own whose rules are a preset's is that preset there.)
        let mut like_standard = standard();
        like_standard.name = RulesetName::Own("Mine".into());
        assert_eq!(read(&Settings { ruleset: like_standard, ..s.clone() }).unwrap().ruleset, standard());
        let blank = settings(3);
        assert_eq!(read(&blank).unwrap(), blank);
        assert_eq!(settings(1).rounds, vec![RoundSettings::default()]);
        for (wins, rounds) in [(1, 1), (TRIPLE_BATTLE, 3), (4, 7), (saito_match::MAX_FIRST_TO, 19)] {
            let set = settings(wins);
            assert_eq!((set.first_to(), set.rounds.len()), (wins, rounds));
            let back = read(&set).unwrap();
            assert_eq!((back.first_to(), &back), (wins, &set));
        }
        let mut other = s.clone();
        other.game = "exe5".into();
        assert!(read(&other).unwrap_err().contains("no stage"));
        // (Open builds, no custom screen time limit, and the ruleset as
        // written: one per build, nothing held back, for all or by key.)
        let ruleset = |w: &mut Writer| {
            w.put(&false);
            w.put(&0u16);
            w.put(&true);
            w.uvarint(0);
            w.uvarint(0);
        };
        let mut bytes = Vec::new();
        let mut w = Writer(&mut bytes);
        w.put(&"exe6".to_string());
        ruleset(&mut w);
        w.put(&false);
        w.put(&1u8);
        w.put(&"no-such-stage".to_string());
        w.put(&String::new());
        assert_eq!(Settings::from_bytes(&content, &r, &bytes).unwrap_err(), "round 1: no stage no-such-stage in exe6");
        // A ruleset of a category or an item the game hasn't is refused.
        let mut bytes = Vec::new();
        let mut w = Writer(&mut bytes);
        w.put(&"exe6".to_string());
        w.put(&false);
        w.put(&0u16);
        w.put(&false);
        w.uvarint(1);
        w.put(&"folder".to_string());
        w.uvarint(1);
        w.put(&"no-such-chip".to_string());
        w.uvarint(0);
        w.put(&false);
        w.put(&1u8);
        w.put(&String::new());
        w.put(&String::new());
        assert!(Settings::from_bytes(&content, &r, &bytes).unwrap_err().contains("no-such-chip"));
        // (What the set is first to is the byte after the game, open
        // setups, the custom screen time limit, the ruleset and the pool's
        // switch.)
        let first_to = 1 + "exe6".len() + 1 + 1 + 1 + 1 + 1 + 1;
        assert_eq!(blank.to_bytes(&content)[first_to], 3);
        for wins in [0, saito_match::MAX_FIRST_TO + 1] {
            let mut none = blank.to_bytes(&content);
            none[first_to] = wins;
            assert_eq!(Settings::from_bytes(&content, &r, &none).unwrap_err(), format!("first to {wins}: a set is first to 1 to 10"));
        }
        // The custom screen's time limit: a new lobby's 60 seconds, each of
        // the others and none read back, and both commit to it; one a match
        // can't have is refused.
        assert_eq!(blank.custom_screen_time, Some(saito_match::DEFAULT_CUSTOM_SCREEN_TIME));
        assert_eq!(s.custom_screen_time, None, "a match that states none");
        for time in saito_match::CUSTOM_SCREEN_TIMES.map(Some).into_iter().chain([None]) {
            let timed = Settings { custom_screen_time: time, ..blank.clone() };
            assert_eq!(read(&timed).unwrap(), timed);
            assert_eq!(timed.hash(&content) == blank.hash(&content), time == blank.custom_screen_time, "{time:?}");
        }
        let mut odd = blank.to_bytes(&content);
        odd[1 + "exe6".len() + 1] = 50;
        assert_eq!(Settings::from_bytes(&content, &r, &odd).unwrap_err(), "custom screen time 50: a match's is 30, 45, 60, 90, 120 seconds, or none");
        // Backgrounds from the pool, one round on another game's: both read back, and both commit to the pick.
        let pool = Settings { backgrounds: BackgroundPick::Pool, ..blank.clone() };
        assert_eq!(read(&pool).unwrap(), pool);
        assert_ne!(pool.hash(&content), blank.hash(&content));
        let own = Settings { backgrounds: BackgroundPick::GamePool, ..blank.clone() };
        assert_eq!(read(&own).unwrap(), own);
        assert_ne!(own.hash(&content), pool.hash(&content));
        let mut foreign = pool.clone();
        foreign.rounds[1].background = Some("exe4:acdc-area".into());
        assert_eq!(read(&foreign).unwrap(), foreign);
        foreign.rounds[1].background = Some("exe4:nowhere".into());
        assert_eq!(read(&foreign).unwrap_err(), "round 2: no background exe4:nowhere in the background pool");
    }

    /// EXE5's partners' programs held back for one navi's partners go by the navi's name and the program's, and the
    /// other side holds the same rules.
    #[test]
    fn bans_by_navi_go_by_name() {
        let content = saito_match::testing::exe5_content();
        let r = Rulesets::of(&content, "exe5").unwrap();
        let ids = saito_match::ids::entry(&content, "exe5", "partycust_programs", "p-btlpk2").unwrap().0;
        let protoman = saito_match::ids::navi(&content, "exe5", "protoman").unwrap().0;
        let mut own = r.preset("masters_5ds_mixed").unwrap().clone();
        own.name = RulesetName::Own("Masters".into());
        own.set_allowed_for(r.category("party.programs").unwrap(), protoman, &saito_match::ruleset::Item::of(ids), false);
        let m = saito_match::pick::live(&content, "exe5", 9, None).unwrap();
        let owned = Settings { ruleset: own.clone(), ..Settings::of_match(&m, r.presets[0].clone()) };
        let bytes = owned.to_bytes(&content);
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("protoman") && text.contains("p-btlpk2"), "by name: {text}");
        let theirs = Settings::from_bytes(&content, &r, &bytes).unwrap();
        assert!(theirs.ruleset.same_rules(&own) && theirs.hash(&content) == owned.hash(&content));
        assert!(!theirs.ruleset.allows_for("party.programs", protoman, &saito_match::ruleset::Item::of(ids)));
    }

    /// With the backgrounds from the pool, both peers draw each round's from it alike, by the seed from both
    /// nonces: the same match, other games' backgrounds among its rounds', and the same set.
    #[test]
    fn peers_draw_the_same_pool_backgrounds() {
        let content = saito_match::testing::exe6_content();
        let mut games = std::collections::BTreeSet::new();
        for rounds in [5, 7] {
            let s = Settings { backgrounds: BackgroundPick::Pool, ..settings(rounds) };
            let [h, j] = agree(&content, &s, [side(&content, 3), side(&content, 4)]);
            assert_eq!((h.seed, &h.m), (j.seed, &j.m));
            assert_eq!(format!("{:?}", h.set.first()), format!("{:?}", j.set.first()));
            for p in h.m.places(&content, h.seed).unwrap() {
                assert!(content.pool_backgrounds().contains(&p.background));
                games.insert(content.background_of(p.background).unwrap().0.to_string());
            }
        }
        assert!(games.len() > 1, "other games' among them: {games:?}");
    }

    /// Two peers agree each kind of arena alike (every part from the seed;
    /// a stage alone; a background alone; a random match's three, stated;
    /// five of every kind; one round; a set first to 4's seven), each
    /// player's side on their side,
    /// every place stated as the seed picks those left, the seed from both
    /// nonces; the set both start is the same.
    #[test]
    fn peers_agree_each_arena() {
        let content = saito_match::testing::exe6_content();
        let m = saito_match::pick::live(&content, "exe6", 9, None).unwrap();
        let stage = RoundSettings { stage: m.rounds[0].stage, background: None };
        let background = RoundSettings { stage: None, background: m.rounds[1].background.clone() };
        let five = vec![RoundSettings::default(), stage.clone(), background.clone(), m.rounds[2].clone(), RoundSettings::default()];
        let seven = vec![RoundSettings::default(); saito_match::rounds_for(4)];
        for rounds in [vec![RoundSettings::default(); saito_match::rounds_for(TRIPLE_BATTLE)], vec![stage], vec![background], m.rounds.clone(), five, seven] {
            let s = Settings { rounds: rounds.clone(), ..settings(1) };
            let sides = [side(&content, 3), side(&content, 4)];
            let [h, j] = agree(&content, &s, sides.clone());
            assert_eq!((h.side, j.side), (0, 1));
            assert_eq!(h.seed, j.seed);
            assert_eq!((&h.m, &h.sides), (&j.m, &j.sides));
            assert_eq!(h.sides, sides);
            assert_eq!((h.m.rounds.len(), h.m.first_to()), (rounds.len(), s.first_to()));
            for (stated, asked) in h.m.rounds.iter().zip(&rounds) {
                assert!(stated.stage.is_some() && stated.background.is_some());
                assert!(asked.stage.is_none() || asked.stage == stated.stage);
                assert!(asked.background.is_none() || asked.background == stated.background);
            }
            assert_eq!(format!("{:?}", h.set.first()), format!("{:?}", j.set.first()));
        }
    }

    /// The custom screen's time limit is the match's: the host's change is
    /// both lobbies', and the match both agree, its replay's match and its
    /// rounds have it (in ticks, the round's setup's).
    #[test]
    fn the_custom_screen_time_is_the_matchs() {
        let content = saito_match::testing::exe6_content();
        let now = Instant::now();
        let mut lobbies = pair(&content, [settings(1), settings(1)], [built(&content, "gregar"), built(&content, "falzar")]);
        assert!(lobbies[0].set_custom_screen_time(Some(90)));
        run(&mut lobbies, now, 4, &mut |_, _| {});
        assert_eq!([0, 1].map(|i| lobbies[i].settings().custom_screen_time), [Some(90); 2]);
        for time in [Some(90), None] {
            let s = Settings { custom_screen_time: time, ..settings(1) };
            for a in agree(&content, &s, [built(&content, "gregar"), built(&content, "falzar")]) {
                assert_eq!(a.m.custom_screen_time, time);
                assert_eq!(a.set.first().custom_screen_limit, time.map(|t| t * 60));
            }
        }
    }

    /// A host's lobby starts on the settings it is made with (what its
    /// player set while waiting for the other: the user, "the host should be
    /// able to change settings before the joiner joins"), and the joiner
    /// takes them whole as it comes in.
    #[test]
    fn the_joiner_takes_what_the_host_set_before_it_came() {
        let content = saito_match::testing::exe6_content();
        let now = Instant::now();
        let set = Settings { open_setups: true, custom_screen_time: None, ruleset: standard(), ..settings(4) };
        let mut lobbies = pair(&content, [set.clone(), settings(1)], [built(&content, "gregar"), built(&content, "falzar")]);
        run(&mut lobbies, now, 4, &mut |_, _| {});
        assert_eq!([lobbies[0].settings().clone(), lobbies[1].settings().clone()], [set.clone(), set]);
    }

    /// The settings are the match's and the host's alone: a joiner coming
    /// into the lobby takes the host's; the host changes First to, open
    /// setups, the custom screen's time limit and the ruleset, and the
    /// joiner's lobby shows the same, both ready marks cleared; the joiner
    /// changes none of them, and settings a joiner's peer says it changed
    /// anyway (a peer that breaks the protocol) are the host's to ignore,
    /// the joiner taking the host's back; and what both then ready on is
    /// what is agreed, the ruleset and open setups reaching both hosts
    /// with the agreement.
    #[test]
    fn the_settings_are_the_hosts() {
        let content = saito_match::testing::exe6_content();
        let now = Instant::now();
        let both = |lobbies: &[Lobby; 2]| -> [Settings; 2] { [lobbies[0].settings().clone(), lobbies[1].settings().clone()] };
        let marks = |lobbies: &[Lobby; 2]| -> [bool; 4] { [lobbies[0].ready(), lobbies[1].ready(), lobbies[0].their_ready(), lobbies[1].their_ready()] };
        // The joiner last played single battles; the host's lobby is a
        // triple battle. The joiner's shows the host's once it hears it,
        // and its player isn't ready for settings they hadn't seen.
        let mut lobbies = pair(&content, [settings(TRIPLE_BATTLE), settings(1)], [built(&content, "gregar"), built(&content, "falzar")]);
        run(&mut lobbies, now, 4, &mut |_, _| {});
        assert_eq!(both(&lobbies), [settings(TRIPLE_BATTLE), settings(TRIPLE_BATTLE)]);
        assert_eq!(marks(&lobbies), [true, false, false, true], "the joiner readied on other settings");
        assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)));
        // The joiner readies; before the host has heard it, the host makes
        // it a single battle: both show that, and both marks are clear.
        lobbies[1].set_ready(true);
        assert!(lobbies[0].set_first_to(1));
        assert!(!marks(&lobbies)[0], "the player who changes them isn't ready for them yet");
        run(&mut lobbies, now, 4, &mut |_, _| {});
        assert_eq!(both(&lobbies), [settings(1), settings(1)]);
        assert_eq!(marks(&lobbies), [false; 4]);
        // The joiner changes nothing: not First to, open setups, the time
        // limit or the ruleset, nor all of them at once.
        lobbies[1].set_ready(true);
        assert!(!lobbies[1].set_first_to(TRIPLE_BATTLE));
        assert!(!lobbies[1].set_open_setups(true));
        assert!(!lobbies[1].set_custom_screen_time(None));
        assert!(!lobbies[1].set_ruleset(rulesets().preset("masters_mixed").unwrap().clone()));
        assert!(!lobbies[1].propose(open(settings(TRIPLE_BATTLE))));
        assert_eq!(both(&lobbies), [settings(1), settings(1)]);
        run(&mut lobbies, now, 4, &mut |_, _| {});
        assert_eq!(both(&lobbies), [settings(1), settings(1)]);
        assert_eq!(marks(&lobbies), [false, true, true, false], "the joiner's mark stands");
        // A joiner's peer that says it changed them anyway, of a stamp
        // above the host's: the host keeps its own and isn't taken for
        // ready on them, and the joiner takes the host's back.
        lobbies[1].put(open(settings(TRIPLE_BATTLE)));
        lobbies[1].set_ready(true);
        lobbies[0].set_ready(true);
        run(&mut lobbies, now, 6, &mut |_, _| {});
        assert_eq!(both(&lobbies), [settings(1), settings(1)]);
        assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)));
        assert_eq!(marks(&lobbies), [true, false, false, true], "the joiner isn't ready for the host's");
        // Both ready; the host opens the setups as the agreement is under
        // way: it is taken back, both show open setups, both marks are
        // clear again.
        lobbies[1].set_ready(true);
        for from in [0, 1, 0] {
            let _ = lobbies[from].poll(now);
            for d in lobbies[from].outgoing() {
                lobbies[1 - from].receive(now, &d);
            }
        }
        assert!(lobbies[0].set_open_setups(true));
        run(&mut lobbies, now, 6, &mut |_, _| {});
        let shown = open(settings(1));
        assert_eq!(both(&lobbies), [shown.clone(), shown.clone()]);
        assert_eq!(marks(&lobbies), [false; 4]);
        assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)));
        // The host picks the game's first preset, then each in turn: both
        // show it, and both marks are clear.
        assert!(lobbies[0].set_ruleset(standard()));
        run(&mut lobbies, now, 6, &mut |_, _| {});
        assert_eq!(both(&lobbies)[1].ruleset.name, RulesetName::Preset("masters".into()), "the host's ruleset");
        for preset in rulesets().presets.iter().rev() {
            // (Under one version's preset the other's build can't be ready.)
            lobbies[0].set_ready(true);
            lobbies[1].set_ready(true);
            assert!(lobbies[0].set_ruleset(preset.clone()));
            run(&mut lobbies, now, 6, &mut |_, _| {});
            let with = Settings { ruleset: preset.clone(), ..both(&lobbies)[0].clone() };
            assert_eq!(both(&lobbies), [with.clone(), with], "{:?}", preset.name);
            assert_eq!(marks(&lobbies), [false; 4], "{:?}", preset.name);
            assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)));
        }
        lobbies[0].set_ruleset(settings(1).ruleset);
        lobbies[0].set_first_to(TRIPLE_BATTLE);
        run(&mut lobbies, now, 6, &mut |_, _| {});
        let agreed = open(settings(TRIPLE_BATTLE));
        assert_eq!(both(&lobbies), [agreed.clone(), agreed.clone()]);
        // One ready isn't an agreement; both are, on what both show.
        lobbies[0].set_ready(true);
        run(&mut lobbies, now, 6, &mut |_, _| {});
        assert_eq!(marks(&lobbies), [true, false, false, true]);
        assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)));
        lobbies[1].set_ready(true);
        run(&mut lobbies, now, 20, &mut |_, _| {});
        load(&mut lobbies, now);
        for l in &mut lobbies {
            let a = started(l, now);
            assert_eq!(a.settings, agreed);
            assert!(a.open_setups() && a.m.first_to() == TRIPLE_BATTLE);
        }
    }

    /// In each of the three games, a ruleset that allows no patch cards (the
    /// No patch cards preset) refuses a build that holds any, each card a
    /// problem of its own at its entry, where before such a build was
    /// played without them; the same builds play under Standard as they
    /// are, cards and all; and without their cards they play under it.
    #[test]
    fn in_each_game_a_ruleset_allowing_no_patch_cards_refuses_a_build_with_cards() {
        use saito_battle::rules::Fact;
        use saito_content_api::{Registry, Value};
        use saito_match::Wrong;
        use saito_match::facts::PATCH_CARDS;
        use saito_match::testing::{exe4_content, exe5_content, exe6_content, patch_cards};
        for (content, game, versions, card) in [
            (exe4_content(), "exe4", ["redsun", "bluemoon"], "017-custom2"),
            (exe5_content(), "exe5", ["protoman", "colonel"], "quaker"),
            (exe6_content(), "exe6", ["gregar", "falzar"], "canodumb"),
        ] {
            let rulesets = saito_match::testing::rulesets(game);
            let builds = saito_match::build::Builds::of(&content, game).unwrap();
            let card = saito_match::ids::entry(&content, game, PATCH_CARDS, card).unwrap();
            let with = versions.map(|version| {
                let mut side = builds.new_build(&content, version).unwrap();
                // (EXE4's list holds a card with the slot it is in.)
                let cards = if game == "exe4" {
                    vec![Fact::Record(vec![("card", Fact::Value(Value::Def(Registry::Entry, card.0))), ("slot", Fact::Value(Value::Int(0)))])]
                } else {
                    patch_cards(&content, game, saito_match::ids::name_of(&content, Registry::Entry, card.0).unwrap())
                };
                side.set_fact(&content, PATCH_CARDS, &cards).unwrap();
                side
            });
            let bare = with.each_ref().map(|side| side.without_patch_cards(&content));
            let none = Settings::new(game, 1, rulesets.preset("senior").unwrap().clone());
            let standard = Settings::new(game, 1, rulesets.first().clone());
            for side in &with {
                let problems = none.checked(&content, &rulesets, side).problems;
                assert_eq!(problems.len(), 1, "{game}");
                assert_eq!((&problems[0].what, problems[0].field.as_deref(), problems[0].entry), (&Wrong::NotAllowed { registry: Registry::Entry, item: saito_match::ruleset::Item::of(card.0), entries: vec![0] }, Some(PATCH_CARDS), Some(0)), "{game}");
            }
            // In the lobby: neither can ready, and nothing is agreed.
            let now = Instant::now();
            let mut lobbies = pair(&content, [none.clone(), none.clone()], with.clone());
            assert!(lobbies.iter().all(|l| !l.ready() && l.problems().len() == 1), "{game}");
            run(&mut lobbies, now, 6, &mut |_, _| {});
            assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)), "{game}");
            // Under Standard they are played as they are; without their cards, under none too.
            let [as_they_are, _] = agree(&content, &standard, with.clone());
            assert_eq!((&as_they_are.sides, &as_they_are.m.sides), (&with, &with), "{game}");
            let [bare_none, _] = agree(&content, &none, bare.clone());
            assert_eq!(bare_none.sides, bare, "{game}");
        }
    }

    /// A build is checked under the agreed ruleset. One that holds a chip the
    /// host's ruleset doesn't allow can be readied under Standard; when the
    /// host picks that ruleset, the joiner's lobby adopts it and checks its
    /// own build again: it has a problem, typed (the chip isn't allowed, at
    /// its first entry), and its player can't be ready until the host picks
    /// another; the check is a build's, the one a build screen asks. A build
    /// of two versions' things is refused under one version per build and
    /// played under Mixed. A program that readies and reveals a refused
    /// build anyway is refused: the other is told their build breaks a rule,
    /// and it is told its own does, each with the problem. And a ruleset
    /// agreed reaches both with the match, the builds as they are.
    #[test]
    fn a_build_holding_what_the_ruleset_bans_cant_be_played() {
        use saito_content_api::Registry;
        use saito_match::Wrong;
        let content = saito_match::testing::exe6_content();
        let now = Instant::now();
        let r = rulesets();
        // The joiner's build holds a Spreader at its fourth entry, which the
        // host's (a new save's folder) doesn't; the host's own ruleset holds it
        // back.
        let mut joiner = built(&content, "falzar");
        let held = content.defs.chip_by_key("spreadr1").unwrap();
        let first = 3;
        let mut folder = joiner.folder(&content);
        folder.chips[first] = Some(saito_battle::custom::FolderChip::new(held, content.chip(held).codes[0]));
        joiner.set_folder(&content, &folder).unwrap();
        assert!(Checked::under(&content, "exe6", &joiner, &r, &standard()).ready());
        let mut no_chip = Ruleset::open(RulesetName::Own("No chip".into()));
        no_chip.one_per_build = true;
        no_chip.set_allowed("folder", &saito_match::ruleset::Item::of(held.0), false);
        let banned = Wrong::NotAllowed { registry: Registry::Chip, item: saito_match::ruleset::Item::of(held.0), entries: vec![first] };
        let whats = |problems: &[Problem]| -> Vec<Wrong> { problems.iter().map(|p| p.what.clone()).collect() };
        let under = Settings { ruleset: no_chip.clone(), ..settings(1) };
        assert_eq!(under.checked(&content, &r, &joiner).problems, Checked::under(&content, "exe6", &joiner, &r, &no_chip).problems);
        assert_eq!(whats(&under.checked(&content, &r, &joiner).problems), [banned.clone()]);
        assert_eq!(under.checked(&content, &r, &joiner).problems[0].entry, Some(first));

        // In the lobby: both ready under Standard; the host picks its own.
        let standard_one = Settings { ruleset: standard(), ..settings(1) };
        let mut lobbies = pair(&content, [standard_one.clone(), standard_one.clone()], [built(&content, "gregar"), joiner.clone()]);
        assert!(lobbies[1].problems().is_empty() && lobbies[1].ready());
        assert!(lobbies[0].set_ruleset(no_chip.clone()));
        run(&mut lobbies, now, 6, &mut |_, _| {});
        // (The joiner holds the host's ruleset without its name: theirs.)
        let held_there = under.clone();
        assert_eq!(lobbies[1].settings().ruleset.name, RulesetName::Theirs, "the host's name for it doesn't travel");
        assert!(lobbies[1].settings().ruleset.same_rules(&no_chip) && !lobbies[1].ready());
        assert_eq!(Settings { ruleset: no_chip.clone(), ..lobbies[1].settings().clone() }, held_there);
        assert_eq!(lobbies[0].settings().ruleset.name, no_chip.name, "the host keeps its own name for it");
        assert_eq!(whats(lobbies[1].problems()), [banned.clone()]);
        assert_eq!(lobbies[1].problems()[0].side, Some(0), "this player's own");
        assert_eq!(lobbies[1].side(), &joiner, "nothing is taken out of it");
        // It can't be ready so; the host can, and nothing is agreed.
        assert!(!lobbies[1].set_ready(true) && !lobbies[1].ready());
        assert!(lobbies[0].set_ready(true));
        run(&mut lobbies, now, 6, &mut |_, _| {});
        assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)) && !lobbies[0].their_ready());

        // A build of two versions' things: two of Falzar's Crosses with
        // three of Gregar's. Refused under Standard (one per build), played
        // under Mixed.
        let crosses = r.category("crosses").unwrap();
        let gregar = r.group_items(crosses, r.group("gregar").unwrap());
        let falzar = r.group_items(crosses, r.group("falzar").unwrap());
        let mut mixed = saito_match::build::Builds::of(&content, "exe6").unwrap().new_build(&content, "gregar").unwrap();
        let forms: Vec<saito_battle::rules::Fact> =
            gregar[..3].iter().chain(&falzar[..2]).map(|h| saito_battle::rules::Fact::Value(saito_content_api::Value::Def(Registry::Form, h.def))).collect();
        mixed.set_fact(&content, "crosses", &forms).unwrap();
        lobbies[1].set_side(mixed.clone());
        assert!(lobbies[0].set_ruleset(standard()));
        run(&mut lobbies, now, 6, &mut |_, _| {});
        // (Every thing it holds of either version: none is taken for the build's own.)
        let held: std::collections::BTreeSet<_> = match whats(lobbies[1].problems()).as_slice() {
            [Wrong::Mixed { groups, items }] if *groups == ["gregar", "falzar"] => items.iter().cloned().collect(),
            other => panic!("{other:?}"),
        };
        assert!(gregar[..3].iter().chain(&falzar[..2]).all(|h| held.contains(&(Registry::Form, h.clone()))), "{held:?}");
        assert!(lobbies[0].set_ruleset(r.preset("masters_mixed").unwrap().clone()));
        run(&mut lobbies, now, 6, &mut |_, _| {});
        assert!(lobbies[1].problems().is_empty());

        // The host picks Standard again and the joiner brings its first
        // build: both ready, and the ruleset is agreed with the match.
        assert!(lobbies[0].set_ruleset(standard()));
        assert!(lobbies[0].set_open_setups(true));
        lobbies[1].set_side(joiner.clone());
        run(&mut lobbies, now, 6, &mut |_, _| {});
        assert!(lobbies[0].set_ready(true) && lobbies[1].set_ready(true));
        run(&mut lobbies, now, 20, &mut |_, _| {});
        load(&mut lobbies, now);
        for l in &mut lobbies {
            let a = started(l, now);
            assert_eq!(a.settings, open(standard_one.clone()));
            assert!(a.open_setups() && a.sides[1] == joiner);
        }

        // A program that doesn't hold its own player to the check: under the
        // ruleset, the host's peer readies all the same with the build it
        // holds back.
        let mut lobbies = pair(&content, [under.clone(), under.clone()], [joiner.clone(), built(&content, "gregar")]);
        assert!(!lobbies[0].ready());
        (lobbies[0].ready, lobbies[0].changed) = (true, true);
        lobbies[0].revision += 1;
        run(&mut lobbies, now, 20, &mut |_, _| {});
        let [h, j] = [0, 1].map(|i| failed(&mut lobbies[i], now));
        let Reason::TheirBuild { problems } = &j.reason else { panic!("{j:?}") };
        assert_eq!(whats(problems), [banned.clone()]);
        assert!(j.detail.starts_with("can't play: the other player's side breaks the rules: "), "{j:?}");
        let Reason::YourBuild { problems } = &h.reason else { panic!("{h:?}") };
        assert_eq!(whats(problems), [banned]);
        assert!(h.detail.starts_with("the other side refused: can't play: the other player's side breaks the rules: "), "{h:?}");
    }

    /// A Reveal that isn't what its peer committed to is refused, a
    /// tampered nonce or a tampered side alike: the other peer stops saying
    /// so, and the tampered one hears it.
    #[test]
    fn a_tampered_reveal_is_refused() {
        let content = saito_match::testing::exe6_content();
        let s = settings(TRIPLE_BATTLE);
        // (The joiner's Reveal: its kind, the two revisions it is of, then
        // the nonce, then its side.)
        for (what, at) in [("nonce", 3usize), ("side", 14)] {
            let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
            run(&mut lobbies, Instant::now(), 20, &mut |from, d| {
                if from == 1 && d[0] == Kind::Reveal as u8 {
                    d[at] ^= 1;
                }
            });
            let host = failed(&mut lobbies[0], Instant::now());
            assert_eq!((host.reason, host.detail.as_str()), (Reason::Protocol, "can't play: the other side's Reveal doesn't match its commitment"), "{what}");
            let join = failed(&mut lobbies[1], Instant::now());
            assert_eq!((join.reason, join.detail.as_str()), (Reason::Protocol, "the other side refused: can't play: the other side's Reveal doesn't match its commitment"), "{what}");
        }
    }

    /// A Reveal of an agreement that was taken back, which comes late, is
    /// not the next agreement's: it is left, and the two agree when the
    /// next one's comes.
    #[test]
    fn a_reveal_of_an_agreement_taken_back_is_left() {
        let content = saito_match::testing::exe6_content();
        let now = Instant::now();
        let s = settings(TRIPLE_BATTLE);
        let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
        // Both commit and reveal; no Reveal arrives (the joiner's first is
        // kept, on its way).
        let mut late = None;
        run(&mut lobbies, now, 6, &mut |from, d| {
            if d[0] == Kind::Reveal as u8 {
                if from == 1 && late.is_none() {
                    late = Some(d.clone());
                }
                d.clear();
            }
        });
        let late = late.expect("the joiner revealed");
        assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)));
        // The host's player takes their ready back and gives it again; the
        // old Reveal comes then, and is what the host has of the joiner's
        // when the two have committed again (the joiner's new one is still
        // on its way): it is left, and nobody is refused.
        lobbies[0].set_ready(false);
        lobbies[0].set_ready(true);
        lobbies[0].receive(now, &late);
        run(&mut lobbies, now, 6, &mut |from, d| {
            if from == 1 && d[0] == Kind::Reveal as u8 {
                assert_ne!(*d, late, "a new agreement, a new Reveal");
                d.clear();
            }
        });
        assert!(matches!(lobbies[0].poll(now), Status::Pending), "the host hasn't the joiner's new Reveal");
        assert!(matches!(lobbies[1].poll(now), Status::Loading(_)), "the joiner has the host's");
        // The new one comes (the host says its part again, and the joiner
        // answers it).
        let now = now + RESEND;
        run(&mut lobbies, now, 20, &mut |_, _| {});
        load(&mut lobbies, now);
        let [h, j] = [started(&mut lobbies[0], now), started(&mut lobbies[1], now)];
        assert_eq!((h.seed, &h.m), (j.seed, &j.m));
    }

    /// One player takes their ready back just as the match is agreed: the
    /// other's peer, which has their Reveal and took the match for agreed,
    /// was loading it, and goes back to the lobby with them, not ready.
    /// Both ready again: a new agreement, which both load and start.
    #[test]
    fn a_match_only_one_peer_agreed_goes_back_to_the_lobby() {
        let content = saito_match::testing::exe6_content();
        let now = Instant::now();
        let s = settings(TRIPLE_BATTLE);
        let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
        // The host's Reveal doesn't arrive: the host has the joiner's, and
        // is loading; the joiner still waits for the host's.
        run(&mut lobbies, now, 6, &mut |from, d| {
            if from == 0 && d[0] == Kind::Reveal as u8 {
                d.clear();
            }
        });
        let Status::Loading(first) = lobbies[0].poll(now) else { panic!("the host has the joiner's Reveal") };
        let first = first.seed;
        assert!(matches!(lobbies[1].poll(now), Status::Pending));
        lobbies[0].set_loading(0.5);
        // The joiner's player takes their ready back.
        lobbies[1].set_ready(false);
        run(&mut lobbies, now, 4, &mut |_, _| {});
        assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)), "both are back in the lobby");
        assert_eq!((lobbies[0].ready(), lobbies[1].their_ready(), lobbies[0].loading()), (false, false, 0.0));
        // Both ready again: agreed anew (another seed: the Reveals of the
        // first were spent), loaded, started.
        lobbies[0].set_ready(true);
        lobbies[1].set_ready(true);
        run(&mut lobbies, now, 20, &mut |_, _| {});
        load(&mut lobbies, now);
        let [h, j] = [started(&mut lobbies[0], now), started(&mut lobbies[1], now)];
        assert_eq!((h.seed, &h.m), (j.seed, &j.m));
        assert_ne!(h.seed, first);
    }

    /// Peers of the same minor version play whatever their patch numbers;
    /// another minor or major version can't.
    #[test]
    fn patch_releases_play_together() {
        assert_eq!(netplay_line("0.7.3"), "0.7");
        assert_eq!(netplay_line("1.2.0-rc.1"), "1.2");
        assert_eq!(netplay_line("1.2"), "1.2");
        assert_eq!(netplay_line("0.19.0-canary.42"), "0.19-canary");
        assert!(is_canary_version("0.19.0-canary.42"));
        assert!(!is_canary_version("0.19.0"));
        assert!(!is_canary_version("0.19.0-rc.1"));
        let content = saito_match::testing::exe6_content();
        let at = |engine: &str, role| Compat { engine: engine.into(), ..Compat::new(&content, role) };
        assert_eq!(at("0.7.0", Role::Host).mismatch(&at("0.7.5", Role::Join)), None);
        assert_eq!(at("0.19.0-canary.1", Role::Host).mismatch(&at("0.19.0-canary.2", Role::Join)), None);
        assert_eq!(
            at("0.19.0", Role::Host).mismatch(&at("0.19.0-canary.1", Role::Join)).expect("stable vs canary").reason,
            Reason::DifferentVersion
        );
        for other in ["0.8.0", "1.7.0", "0.6.9"] {
            let failure = at("0.7.0", Role::Host).mismatch(&at(other, Role::Join)).expect(other);
            assert_eq!(failure.reason, Reason::DifferentVersion, "{other}");
        }
    }

    /// Peers that can't play together stop, each with a reason its host can
    /// say: another protocol or engine (the program's version), another
    /// game, other content, a build that breaks a rule; one nobody answers
    /// gives up after the timeout, having said its part every RESEND.
    #[test]
    fn peers_that_cant_play_say_why() {
        let content = saito_match::testing::exe6_content();
        let s = settings(TRIPLE_BATTLE);
        let now = Instant::now();
        // (Each failed: the joiner, who hears the host first, refuses, and
        // the host hears it.)
        let cant = |change: &dyn Fn(&mut [Lobby; 2])| -> [Failure; 2] {
            let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
            change(&mut lobbies);
            run(&mut lobbies, now, 4, &mut |_, _| {});
            [0, 1].map(|i| failed(&mut lobbies[i], now))
        };
        let v = protocol::VERSION;
        let [h, j] = cant(&|l| l[1].compat.protocol += 1);
        assert_eq!((j.reason, j.detail), (Reason::DifferentVersion, format!("can't play: the other side speaks netplay protocol {v}, this one {}", v + 1)));
        assert_eq!((h.reason, h.detail), (Reason::DifferentVersion, format!("the other side refused, speaking netplay protocol {} (this one speaks {v})", v + 1)));
        let [h, j] = cant(&|l| l[1].compat.engine = "0.0.0".into());
        assert_eq!((j.reason, j.detail), (Reason::DifferentVersion, format!("can't play: the other side runs saito {ENGINE}, this one 0.0.0: both must run 0.0.x")));
        assert_eq!((h.reason, h.detail), (Reason::DifferentVersion, format!("the other side refused: can't play: the other side runs saito {ENGINE}, this one 0.0.0: both must run 0.0.x")));
        // Another game: each is told the other's.
        let [h, j] = cant(&|l| l[1].compat.game = "exe5".into());
        assert_eq!((j.reason, j.detail.as_str()), (Reason::DifferentGame { theirs: "exe6".into() }, "can't play: the other side plays exe6, this one exe5: a match is of one game"));
        assert_eq!(h.reason, Reason::DifferentGame { theirs: "exe5".into() });
        let [h, j] = cant(&|l| l[1].compat.content = ContentHash(l[1].compat.content.0 ^ 1));
        assert!(j.reason == Reason::DifferentContent && j.detail.starts_with("can't play: the other side plays other content"), "{j:?}");
        assert!(h.reason == Reason::DifferentContent && h.detail.starts_with("the other side refused: can't play: the other side plays other content"), "{h:?}");
        // Another background pool (other content beside the game's: a round may be drawn on any game's).
        let [h, j] = cant(&|l| l[1].compat.backgrounds ^= 1);
        assert!(j.reason == Reason::DifferentContent && j.detail.starts_with("can't play: the other side has other backgrounds"), "{j:?}");
        assert!(h.reason == Reason::DifferentContent && h.detail.starts_with("the other side refused: can't play: the other side has other backgrounds"), "{h:?}");
        let [h, j] = cant(&|l| l[1].compat.role = Role::Host);
        assert_eq!((j.reason, j.detail.as_str()), (Reason::Protocol, "can't play: both sides host: one hosts and the other joins"));
        assert_eq!(h.reason, Reason::Protocol);
        // A build that breaks a rule (a side nothing was chosen for: its
        // folder is empty): its player can't be ready, and its peer says
        // what is wrong.
        let mut lobbies = pair(&content, [s.clone(), s.clone()], [Side::fresh(&content, "exe6").unwrap(), side(&content, 4)]);
        assert!(!lobbies[0].ready() && !lobbies[0].set_ready(true) && !lobbies[0].problems().is_empty());
        assert!(lobbies[1].ready() && lobbies[1].problems().is_empty());
        run(&mut lobbies, now, 6, &mut |_, _| {});
        assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)));
        // A program that readies it all the same makes no match of it: its
        // own peer stops, with what is wrong, and the other with it. (The
        // other's own refusal of such a build, typed on both sides:
        // `a_build_legal_only_by_its_cards_cant_be_played_without_them`.)
        (lobbies[0].ready, lobbies[0].changed) = (true, true);
        lobbies[0].revision += 1;
        run(&mut lobbies, now, 20, &mut |_, _| {});
        let [h, j] = [0, 1].map(|i| failed(&mut lobbies[i], now));
        assert!(matches!(&h.reason, Reason::YourBuild { problems } if !problems.is_empty()), "{h:?}");
        assert!(matches!(&j.reason, Reason::TheirBuild { .. } | Reason::Protocol), "{j:?}");
        // Nobody answers.
        let timeout = Duration::from_secs(10);
        let mut alone = Lobby::new(Role::Join, &content, rulesets(), s, side(&content, 3), 7, timeout);
        assert!(matches!(alone.poll(now), Status::Pending));
        assert!(matches!(alone.poll(now + RESEND / 2), Status::Pending));
        assert!(matches!(alone.poll(now + RESEND), Status::Pending));
        assert_eq!(alone.outgoing().len(), 2, "said at once, and again after RESEND");
        let none = failed(&mut alone, now + timeout);
        assert_eq!((none.reason, none.detail.as_str()), (Reason::NoAnswer, "no answer from the other side"));
        assert!(alone.outgoing().iter().all(|d| d[0] == Kind::Lobby as u8), "nobody is there to refuse");
    }

    /// A player who leaves says so: the other's lobby ends at once, told
    /// they left, before the match is agreed, while it loads, while it is
    /// played (or its result shown: the lobby carries the match) and back
    /// in the lobby after it, alike.
    #[test]
    fn a_player_who_leaves_says_so() {
        let content = saito_match::testing::exe6_content();
        let now = Instant::now();
        let s = settings(TRIPLE_BATTLE);
        for stage in ["agreeing", "loading", "playing", "in the lobby again"] {
            let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
            if stage == "agreeing" {
                lobbies[0].set_ready(false);
            }
            run(&mut lobbies, now, 20, &mut |_, _| {});
            assert_eq!(matches!(lobbies[1].poll(now), Status::Loading(_)), stage != "agreeing");
            if stage == "playing" || stage == "in the lobby again" {
                load(&mut lobbies, now);
                assert!(lobbies.iter_mut().all(|l| l.channel().is_some() && matches!(l.poll(now), Status::Playing)));
            }
            if stage == "in the lobby again" {
                assert!(lobbies[0].reopen() && lobbies[1].reopen());
                run(&mut lobbies, now, 2, &mut |_, _| {});
            }
            lobbies[1].leave();
            run(&mut lobbies, now, 1, &mut |_, _| {});
            assert_eq!(failed(&mut lobbies[1], now).reason, Reason::Left, "{stage}");
            let host = failed(&mut lobbies[0], now);
            assert_eq!((host.reason, host.detail.as_str()), (Reason::OpponentLeft, "the other side refused: this player left"), "{stage}");
        }
    }

    /// The two players of a match play another in the same lobby. Each
    /// takes the started match's channel, once, and the lobby carries the
    /// match's frames, each marked with the match's seed. Back in the lobby
    /// after it (the match's channels cut off), the settings are as they
    /// were and nobody is ready; what a peer said before the match, come
    /// late, is older than what it says now. One brings another build; both
    /// ready: a new match, of another seed, with that build, and a channel
    /// of its own.
    #[test]
    fn a_lobby_goes_on_after_a_match() {
        let content = saito_match::testing::exe6_content();
        let now = Instant::now();
        let s = open(settings(1));
        let sides = [side(&content, 3), side(&content, 4)];
        let mut lobbies = pair(&content, [s.clone(), s.clone()], sides.clone());
        // (There is no lobby to go back to before a match, and no channel.)
        assert!(!lobbies[0].reopen() && lobbies[0].channel().is_none());
        // What the host's lobby says before the match: its last word is
        // kept, to come late.
        let mut before = None;
        run(&mut lobbies, now, 20, &mut |from, d| {
            if from == 0 && d[0] == Kind::Lobby as u8 {
                before = Some(d.clone());
            }
        });
        let before = before.expect("the host's lobby spoke");
        assert!(lobbies[0].channel().is_none() && !lobbies[0].reopen(), "not while it loads");
        load(&mut lobbies, now);
        let first = [0, 1].map(|i| started(&mut lobbies[i], now));
        assert_eq!(first[0].sides, sides);
        // The match's channel, once each; the lobby says it is played, and
        // carries its frames, which say whose match they are.
        let mut channels = lobbies.each_mut().map(|l| l.channel().expect("the match's channel"));
        assert!(lobbies.iter_mut().all(|l| l.channel().is_none() && matches!(l.poll(now), Status::Playing)));
        assert!(channels.iter().all(|c| c.outlives_match()));
        channels[0].send(b"a frame").unwrap();
        run(&mut lobbies, now, 1, &mut |from, d| {
            if d[0] == Kind::Frame as u8 {
                assert_eq!((from, match_frame(first[0].seed, d)), (0, Some(&b"a frame"[..])));
                assert_eq!(match_frame(first[0].seed ^ 1, d), None);
                assert_eq!(*d, frame_datagram(first[0].seed, b"a frame"));
            }
        });
        assert_eq!(channels[1].recv().unwrap(), Some(&b"a frame"[..]));
        assert_eq!(channels[1].recv().unwrap(), None);
        assert_eq!(channels[0].recv().unwrap(), None);
        // Back to the lobby, both: as it was, nobody ready.
        assert!(lobbies[0].reopen() && lobbies[1].reopen());
        assert!(!lobbies[0].reopen(), "once a match");
        // (What the host said before the match, ready, comes only now: it
        // is older than what it says now, and its mark isn't one.)
        lobbies[1].receive(now, &before);
        assert!(!lobbies[1].their_ready());
        // (A channel of the match before says nothing more, and hears
        // nothing.)
        channels[0].send(b"late").unwrap();
        lobbies[1].receive(now, &frame_datagram(first[0].seed, b"late"));
        run(&mut lobbies, now, 4, &mut |_, d| assert!(!d.ends_with(b"late"), "a channel of the match before says nothing more"));
        assert_eq!(channels[1].recv().unwrap(), None);
        assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)));
        for l in &lobbies {
            assert_eq!((l.settings(), l.ready(), l.their_ready(), l.their_reopened()), (&s, false, false, false));
        }
        // The joiner brings another build; both ready: another match.
        let another = elecman(&content);
        lobbies[1].set_side(another.clone());
        for l in &mut lobbies {
            l.set_ready(true);
        }
        run(&mut lobbies, now, 20, &mut |_, _| {});
        load(&mut lobbies, now);
        let second = [0, 1].map(|i| started(&mut lobbies[i], now));
        assert_ne!(second[0].seed, first[0].seed, "another match, another seed");
        assert_eq!((second[0].seed, &second[0].m), (second[1].seed, &second[1].m));
        assert_eq!(second[0].sides, [sides[0].clone(), another]);
        assert!(second[0].open_setups() && second[0].settings == s);
        // Its channel is its own: the first match's hears none of it.
        let mut next = lobbies.each_mut().map(|l| l.channel().expect("the second match's channel"));
        next[1].send(b"a frame of the second").unwrap();
        run(&mut lobbies, now, 1, &mut |_, _| {});
        assert_eq!(next[0].recv().unwrap(), Some(&b"a frame of the second"[..]));
        assert_eq!(channels[0].recv().unwrap(), None);
    }

    /// One player is back in the lobby while the other still looks at the
    /// result. The one in the lobby sees the other not ready, and isn't
    /// disturbed by the match's frames the other's player goes on sending;
    /// with its lobby's messages it says its own player's last frame again,
    /// which the other's player has, until it hears the other's lobby. The
    /// other's peer knows it is waited for, and takes nothing of the lobby
    /// while its match is up; when it comes back it has the settings as
    /// they were changed meanwhile and sees who is ready. A frame of the
    /// match before, come late into the next match's loading, starts
    /// nothing; one of the next match does.
    #[test]
    fn one_player_is_back_in_the_lobby_before_the_other() {
        let content = saito_match::testing::exe6_content();
        let mut now = Instant::now();
        let s = settings(TRIPLE_BATTLE);
        let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
        run(&mut lobbies, now, 20, &mut |_, _| {});
        load(&mut lobbies, now);
        let first = started(&mut lobbies[0], now).seed;
        let [mut host, mut joiner] = lobbies.each_mut().map(|l| l.channel().expect("the match's channel"));
        // The match: frames each way. The host's player says its last, and
        // is dropped (its set is over); the host is back in the lobby.
        joiner.send(b"the joiner's frame").unwrap();
        host.send(b"the host's last frame").unwrap();
        run(&mut lobbies, now, 1, &mut |_, _| {});
        assert_eq!((host.recv().unwrap().map(<[u8]>::to_vec), joiner.recv().unwrap().map(<[u8]>::to_vec)), (Some(b"the joiner's frame".to_vec()), Some(b"the host's last frame".to_vec())));
        drop(host);
        assert!(lobbies[0].reopen());
        // The joiner's player goes on (its result is shown): its frames are
        // none of the host's lobby's. The host says its last frame again
        // with its lobby's messages, and the joiner's player has it.
        for _ in 0..3 {
            now += RESEND;
            joiner.send(b"the joiner's frame").unwrap();
            // (The joiner's peer says, with its player's frames, that it has
            // loaded, every RESEND through the match: it is heard on the
            // link even when its host ticks no player, its result shown.)
            let mut heard = 0;
            run(&mut lobbies, now, 1, &mut |from, d| heard += (from == 1 && d[0] == Kind::Loading as u8) as u32);
            assert_eq!(heard, 1);
            assert!(matches!(lobbies[0].poll(now), Status::Pending) && matches!(lobbies[1].poll(now), Status::Playing));
            assert!(!lobbies[0].their_ready() && !lobbies[0].their_reopened() && lobbies[1].their_reopened());
            let mut again = 0;
            while let Some(frame) = joiner.recv().unwrap() {
                assert_eq!(frame, b"the host's last frame");
                again += 1;
            }
            assert!(again >= 1, "the host's last frame, again");
        }
        // The host makes it first to 3 and readies, meanwhile: none of it
        // is the joiner's lobby's while its match is up.
        lobbies[0].set_first_to(3);
        lobbies[0].set_ready(true);
        run(&mut lobbies, now, 2, &mut |_, _| {});
        assert_eq!(lobbies[1].settings(), &s, "as the match was agreed");
        // The joiner comes back: the settings as they are now, the host
        // ready, itself not. The host, which hears its lobby, stops saying
        // the frame.
        drop(joiner);
        assert!(lobbies[1].reopen());
        assert!(!lobbies[1].their_ready(), "the host's mark was for the match that was played");
        run(&mut lobbies, now + RESEND, 4, &mut |_, _| {});
        assert_eq!((lobbies[1].settings(), lobbies[1].their_ready(), lobbies[1].ready(), lobbies[0].their_ready()), (&settings(3), true, false, false));
        now += 2 * RESEND;
        run(&mut lobbies, now, 2, &mut |from, d| assert!(!(from == 0 && d[0] == Kind::Frame as u8), "the joiner has ended the match: it needs no more of it"));
        // The next match is agreed; the host has loaded, and waits for the
        // joiner. A frame of the match before isn't the joiner starting.
        lobbies[1].set_ready(true);
        run(&mut lobbies, now, 20, &mut |_, _| {});
        let Status::Loading(a) = lobbies[0].poll(now) else { panic!("agreed again") };
        let second = a.seed;
        assert_ne!(second, first);
        lobbies[0].set_loaded();
        run(&mut lobbies, now, 2, &mut |_, _| {});
        lobbies[0].receive(now, &frame_datagram(first, b"late"));
        assert!(!lobbies[0].their_loaded() && matches!(lobbies[0].poll(now), Status::Loading(_)));
        // A frame of this match is: the joiner has started it. The match's
        // channel has that frame, and not the late one.
        lobbies[0].receive(now, &frame_datagram(second, b"first"));
        assert!(lobbies[0].their_loaded() && matches!(lobbies[0].poll(now), Status::Start(_)));
        let mut channel = lobbies[0].channel().expect("the second match's channel");
        assert_eq!(channel.recv().unwrap(), Some(&b"first"[..]));
        assert_eq!(channel.recv().unwrap(), None);
    }

    /// Once the match is agreed each host loads, and says how far it is:
    /// the other sees it; the match starts on neither before both have
    /// loaded, and on both once they have. A peer that never hears the
    /// other say it has loaded starts on the other's first frame.
    #[test]
    fn the_match_starts_once_both_have_loaded() {
        let content = saito_match::testing::exe6_content();
        let now = Instant::now();
        let s = settings(TRIPLE_BATTLE);
        let loading = |lobbies: &mut [Lobby; 2]| -> [bool; 2] { [0, 1].map(|i| matches!(lobbies[i].poll(now), Status::Loading(_))) };
        let starts = |lobbies: &mut [Lobby; 2]| -> [bool; 2] { [0, 1].map(|i| matches!(lobbies[i].poll(now), Status::Start(_))) };
        let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
        // (Before the match is agreed nothing is loaded, whatever is said.)
        lobbies[0].set_loaded();
        run(&mut lobbies, now, 20, &mut |_, _| {});
        assert_eq!(loading(&mut lobbies), [true, true]);
        assert_eq!((lobbies[0].loading(), lobbies[1].their_loading(), lobbies[1].their_loaded()), (0.0, 0.0, false));
        // Each says how far it is, and the other sees it.
        lobbies[0].set_loading(0.5);
        lobbies[1].set_loading(0.2);
        run(&mut lobbies, now, 2, &mut |_, _| {});
        assert!((lobbies[1].their_loading() - 0.5).abs() < 0.01 && (lobbies[0].their_loading() - 0.2).abs() < 0.01);
        assert!((lobbies[0].loading() - 0.5).abs() < 0.01);
        // The host has loaded; the joiner hasn't: neither starts.
        lobbies[0].set_loaded();
        run(&mut lobbies, now, 4, &mut |_, _| {});
        assert_eq!((lobbies[1].their_loading(), lobbies[1].their_loaded(), lobbies[0].their_loaded()), (1.0, true, false));
        assert_eq!((loading(&mut lobbies), starts(&mut lobbies)), ([true, true], [false, false]));
        // The joiner has: both start, on the same match.
        lobbies[1].set_loaded();
        run(&mut lobbies, now, 4, &mut |_, _| {});
        assert_eq!(starts(&mut lobbies), [true, true]);
        assert_eq!(started(&mut lobbies[0], now).m, started(&mut lobbies[1], now).m);

        // The same, but nothing the host says once it has loaded arrives:
        // the host starts on the joiner's word, the joiner on the host's
        // first frame.
        let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
        run(&mut lobbies, now, 20, &mut |_, _| {});
        lobbies[0].set_loaded();
        lobbies[1].set_loaded();
        run(&mut lobbies, now, 4, &mut |from, d| {
            if from == 0 {
                d.clear();
            }
        });
        assert_eq!(starts(&mut lobbies), [true, false]);
        // (Not a frame of some other match's.)
        let seed = started(&mut lobbies[0], now).seed;
        lobbies[1].receive(now, &frame_datagram(seed ^ 1, &[0, 0, 0]));
        assert_eq!(starts(&mut lobbies), [true, false]);
        lobbies[1].receive(now, &frame_datagram(seed, &[0, 0, 0]));
        assert_eq!(starts(&mut lobbies), [true, true]);
        // (A frame before the match is agreed starts nothing.)
        let mut early = Lobby::new(Role::Join, &content, rulesets(), s, side(&content, 3), 7, Duration::from_secs(10));
        early.receive(now, &frame_datagram(seed, &[0, 0, 0]));
        assert!(matches!(early.poll(now), Status::Pending) && !early.their_loaded());
    }

    /// A peer of another protocol version (whose datagrams may be laid out
    /// another way) is refused on its first field, whatever follows it: its
    /// lobby message and its Hello alike. Nothing is agreed with it.
    #[test]
    fn a_peer_of_another_protocol_is_refused_at_once() {
        let content = saito_match::testing::exe6_content();
        let now = Instant::now();
        let other = protocol::VERSION + 1;
        for kind in [Kind::Lobby, Kind::Hello] {
            let mut said = vec![kind as u8];
            Writer(&mut said).put(&other);
            said.extend_from_slice(b"laid out as that version lays it");
            let mut lobby = Lobby::new(Role::Host, &content, rulesets(), settings(TRIPLE_BATTLE), side(&content, 3), 7, Duration::from_secs(10));
            lobby.set_ready(true);
            lobby.receive(now, &said);
            let failure = failed(&mut lobby, now);
            let detail = format!("can't play: the other side speaks netplay protocol {other}, this one {}", protocol::VERSION);
            assert_eq!((failure.reason, failure.detail), (Reason::DifferentVersion, detail));
            assert!(!lobby.their_present());
            // (It is told so, three times.)
            let refusals = lobby.outgoing();
            assert!(refusals.len() == 3 && refusals.iter().all(|d| d[0] == Kind::Refuse as u8));
        }
    }

    /// Two programs of one protocol whose engines set the agreed match up
    /// differently would differ from the first tick (one without the host's
    /// keys, say, which are in the setup and so in every digest).
    /// Each says its start's digest as it loads: they are told apart before
    /// any tick, as programs of different versions.
    #[test]
    fn programs_that_set_a_match_up_differently_dont_start_it() {
        let content = saito_match::testing::exe6_content();
        let now = Instant::now();
        let s = settings(TRIPLE_BATTLE);
        let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
        run(&mut lobbies, now, 20, &mut |_, _| {});
        // What an engine without the host's keys makes of the agreed match:
        // the same first round but for them, another digest.
        let Status::Loading(a) = lobbies[0].poll(now) else { panic!("agreed") };
        let mut without = a.set.first().clone();
        assert_eq!(without.host_keys, saito_match::HOST_KEYS);
        without.host_keys = saito_battle::HostKeys::NONE;
        let (ours, theirs) = (a.set.start().digest(), saito_battle::Battle::new(without, content.clone()).digest());
        assert_ne!(ours, theirs);
        // Each hears the other say that digest where it has its own (as two
        // such programs would, each of the other): both have loaded, and
        // neither starts.
        for l in &mut lobbies {
            l.set_loaded();
        }
        run(&mut lobbies, now, 4, &mut |_, d| {
            if d[0] == Kind::Loading as u8 {
                let mut r = Reader::new(&d[1..]);
                let (seed, said, parts, loaded): (u32, u64, u8, bool) = (r.get().unwrap(), r.get().unwrap(), r.get().unwrap(), r.get().unwrap());
                assert_eq!(said, ours, "both engines here set it up alike");
                d.truncate(1);
                let mut w = Writer(d);
                w.put(&seed);
                w.put(&theirs);
                w.put(&parts);
                w.put(&loaded);
            }
        });
        // (The joiner, which hears the host's loading first, says so, and
        // the host hears it.)
        let why = format!("can't play: the two programs set the agreed match up differently (its start's digest {ours:016x} here, {theirs:016x} there): they aren't the same engine");
        let [host, join] = [0, 1].map(|i| failed(&mut lobbies[i], now));
        assert_eq!((join.reason, join.detail), (Reason::DifferentVersion, why.clone()));
        assert_eq!((host.reason, host.detail), (Reason::DifferentVersion, format!("the other side refused: {why}")));
        assert!(lobbies.iter_mut().all(|l| !matches!(l.poll(now), Status::Start(_))));
    }

    /// The lobby times the round trip by its own messages: over a link
    /// that takes 30 ms each way, both peers measure about 60 ms, steady,
    /// which is an excellent connection; over one that takes 120 ms each
    /// way, about 240 ms, a poor one.
    #[test]
    fn the_lobby_times_the_round_trip() {
        let content = saito_match::testing::exe6_content();
        for (each_way, quality) in [(30u64, Quality::Excellent), (120, Quality::Poor)] {
            let s = settings(TRIPLE_BATTLE);
            let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
            lobbies[0].set_ready(false);
            assert_eq!(lobbies[0].ping(), None);
            let start = Instant::now();
            // What each said that is on its way, with when it arrives.
            let mut on_the_way: [Vec<(Duration, Vec<u8>)>; 2] = Default::default();
            // (Each peer polls every 5 ms, as a host polls every frame.)
            for step in 0..600u64 {
                let at = Duration::from_millis(5 * step);
                for to in 0..2 {
                    let (due, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut on_the_way[1 - to]).into_iter().partition(|(arrives, _)| *arrives <= at);
                    on_the_way[1 - to] = rest;
                    for (_, d) in due {
                        lobbies[to].receive(start + at, &d);
                    }
                    assert!(matches!(lobbies[to].poll(start + at), Status::Pending));
                    on_the_way[to].extend(lobbies[to].outgoing().into_iter().map(|d| (at + Duration::from_millis(each_way), d)));
                }
            }
            for l in &lobbies {
                let ping = l.ping().expect("timed");
                assert!((ping.ms - 2.0 * each_way as f64).abs() <= 5.0 && ping.jitter_ms <= 5.0, "{each_way} ms each way: {ping:?}");
                assert_eq!(ping.quality(), quality);
            }
        }
    }

    /// EXE6 Random Battle settings roundtrip cleanly (leaving normal settings
    /// wire-identical), non-EXE6 games refuse it, and two peers in a Random
    /// Battle lobby agree even with incomplete custom builds, generating the
    /// exact same shared 30-chip folder and rank stats on both peers.
    #[test]
    fn random_battle_lobby_agrees_with_shared_folder_and_rank_stats() {
        use saito_match::RandomRank;
        let content = saito_match::testing::exe6_content();
        let now = Instant::now();
        let rules = rulesets();

        // Wire roundtrip: None vs Some(Rank1/2/3).
        let base = settings(TRIPLE_BATTLE);
        let base_bytes = base.to_bytes(&content);
        assert_eq!(Settings::from_bytes(&content, &rules, &base_bytes).unwrap(), base);
        for rank in RandomRank::ALL {
            let mut s = base.clone();
            s.random_battle = Some(rank);
            let bytes = s.to_bytes(&content);
            assert_eq!(bytes.len(), base_bytes.len() + 1, "one-byte trailer for {rank:?}");
            assert_eq!(Settings::from_bytes(&content, &rules, &bytes).unwrap(), s);
        }

        // Two peers with incomplete/empty folders can still ready and agree in Random Battle.
        let mut rb = base.clone();
        rb.random_battle = Some(RandomRank::Rank3);
        let empty_side = Side::fresh(&content, "exe6").unwrap();
        let mut lobbies = [
            Lobby::new(Role::Host, &content, rules.clone(), rb.clone(), empty_side.clone(), 11, Duration::from_secs(10)),
            Lobby::new(Role::Join, &content, rules.clone(), base.clone(), empty_side, 22, Duration::from_secs(10)),
        ];
        assert!(lobbies[0].problems().is_empty(), "host ignores own custom build in random battle");
        run(&mut lobbies, now, 4, &mut |_, _| {});
        assert_eq!(lobbies[1].settings().random_battle, Some(RandomRank::Rank3), "joiner adopts host random rank");
        assert!(lobbies[1].problems().is_empty(), "joiner ignores own custom build in random battle");
        lobbies[0].set_ready(true);
        lobbies[1].set_ready(true);
        run(&mut lobbies, now, 20, &mut |_, _| {});
        // Both peers enter Random Battle pre-battle prep with the exact same 30-chip folder.
        let p0 = lobbies[0].random_prep().expect("host in random prep");
        let p1 = lobbies[1].random_prep().expect("joiner in random prep");
        assert_eq!(p0.seed, p1.seed);
        assert_eq!(p0.folder, p1.folder);
        assert_eq!(p0.folder.chips().count(), 30);
        // Each player independently picks their own Regular (<= 30 MB) chip; opponent doesn't see it before ready.
        let reg0 = (0..30u8).find(|&i| p0.folder.chips[i as usize].is_some_and(|c| content.chip(c.id).mb <= 30));
        let reg1 = (0..30u8).rev().find(|&i| p1.folder.chips[i as usize].is_some_and(|c| content.chip(c.id).mb <= 30));
        lobbies[0].set_random_marks(saito_match::random_battle::RandomMarks { regular: reg0, tags: None }).unwrap();
        lobbies[1].set_random_marks(saito_match::random_battle::RandomMarks { regular: reg1, tags: None }).unwrap();
        lobbies[0].set_random_ready(true);
        lobbies[1].set_random_ready(true);
        run(&mut lobbies, now, 20, &mut |_, _| {});
        load(&mut lobbies, now);
        let agreed = [0, 1].map(|i| started(&mut lobbies[i], now));
        assert_eq!(agreed[0].seed, agreed[1].seed);
        assert_eq!(agreed[0].m.random_battle, Some(RandomRank::Rank3));
        assert_eq!(agreed[0].sides, agreed[1].sides);
        assert_eq!(agreed[0].sides[0].folder(&content).chips, agreed[0].sides[1].folder(&content).chips, "both sides share the generated 30-chip folder");
        assert_eq!(agreed[0].sides[0].folder(&content).regular, reg0);
        assert_eq!(agreed[0].sides[1].folder(&content).regular, reg1);
        assert_eq!(agreed[0].sides[0].folder(&content).chips().count(), 30);
        let start = agreed[0].set.start();
        assert_eq!(start.digest(), agreed[1].set.start().digest());
        assert_eq!(start.stats[0].hp, 1200);
        assert_eq!(start.stats[1].hp, 1200);
        assert_eq!(start.stats[0].custom_level, 7);
        assert_eq!(start.stats[0].weapons.back_special, content.defs.weapon_by_key("megaman/shield"));
    }

    #[test]
    fn abd_mode_wire_roundtrip_validation_and_lobby_sync() {
        use saito_match::AbdMode;
        let exe4 = saito_match::testing::exe4_content();
        let exe5 = saito_match::testing::exe5_content();
        let exe6 = saito_match::testing::exe6_content();
        let rules4 = Rulesets::of(&exe4, "exe4").unwrap();
        let rules5 = Rulesets::of(&exe5, "exe5").unwrap();
        let rules6 = Rulesets::of(&exe6, "exe6").unwrap();

        // EXE4 and EXE5 battle rooms default to Legacy Collection; EXE6 defaults to Original.
        let base5 = Settings::new("exe5", TRIPLE_BATTLE, rules5.presets[0].clone());
        assert_eq!(base5.abd_mode, AbdMode::LegacyCollection);
        let base5_bytes = base5.to_bytes(&exe5);
        assert_eq!(Settings::from_bytes(&exe5, &rules5, &base5_bytes).unwrap(), base5);

        let mut orig5 = base5.clone();
        orig5.abd_mode = AbdMode::Original;
        let orig5_bytes = orig5.to_bytes(&exe5);
        assert_eq!(Settings::from_bytes(&exe5, &rules5, &orig5_bytes).unwrap(), orig5);
        for mode in [AbdMode::LegacyCollection, AbdMode::DoubleTeamDs] {
            let mut s = orig5.clone();
            s.abd_mode = mode;
            let bytes = s.to_bytes(&exe5);
            assert_eq!(bytes.len(), orig5_bytes.len() + 1, "one-byte trailer for {mode:?}");
            assert_eq!(Settings::from_bytes(&exe5, &rules5, &bytes).unwrap(), s);
        }

        // EXE4 defaults to LegacyCollection, allows Original, rejects DoubleTeamDs.
        let base4 = Settings::new("exe4", TRIPLE_BATTLE, rules4.presets[0].clone());
        assert_eq!(base4.abd_mode, AbdMode::LegacyCollection);
        assert_eq!(Settings::from_bytes(&exe4, &rules4, &base4.to_bytes(&exe4)).unwrap(), base4);
        let mut s4 = base4.clone();
        s4.abd_mode = AbdMode::Original;
        assert_eq!(Settings::from_bytes(&exe4, &rules4, &s4.to_bytes(&exe4)).unwrap(), s4);
        let mut bad4 = base4.clone();
        bad4.abd_mode = AbdMode::DoubleTeamDs;
        assert!(Settings::from_bytes(&exe4, &rules4, &bad4.to_bytes(&exe4)).is_err());

        // EXE6 defaults to Original and rejects any non-Original ABD mode.
        let mut bad6 = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone());
        assert_eq!(bad6.abd_mode, AbdMode::Original);
        bad6.abd_mode = AbdMode::LegacyCollection;
        assert!(Settings::from_bytes(&exe6, &rules6, &bad6.to_bytes(&exe6)).is_err());

        // Host syncs DoubleTeamDs to joiner in EXE5 lobby and sets effects::ABD_DS in the battle.
        let now = Instant::now();
        let rules5 = Arc::new(rules5);
        let builds5 = saito_match::build::Builds::of(&exe5, "exe5").unwrap();
        let side5 = builds5.new_build(&exe5, &builds5.groups[0].id).unwrap();
        let mut host_settings = base5.clone();
        host_settings.abd_mode = AbdMode::DoubleTeamDs;
        host_settings.abd_chip_cap = Some(5);
        let mut lobbies = [
            Lobby::new(Role::Host, &exe5, rules5.clone(), host_settings, side5.clone(), 101, Duration::from_secs(10)),
            Lobby::new(Role::Join, &exe5, rules5.clone(), base5, side5, 202, Duration::from_secs(10)),
        ];
        assert!(lobbies[0].problems().is_empty(), "host build usable: {:?}", lobbies[0].problems());
        run(&mut lobbies, now, 4, &mut |_, _| {});
        assert_eq!(lobbies[1].settings().abd_mode, AbdMode::DoubleTeamDs, "joiner adopts host abd_mode");
        assert_eq!(lobbies[1].settings().abd_chip_cap, Some(5), "joiner adopts host abd_chip_cap");
        assert!(!lobbies[1].set_abd_mode(AbdMode::Original), "joiner cannot change abd_mode");
        assert!(!lobbies[1].set_abd_chip_cap(None), "joiner cannot change abd_chip_cap");
        assert!(lobbies[0].set_ready(true));
        assert!(lobbies[1].set_ready(true));
        run(&mut lobbies, now, 20, &mut |_, _| {});
        load(&mut lobbies, now);
        let agreed = [0, 1].map(|i| started(&mut lobbies[i], now));
        assert_eq!(agreed[0].m.abd_mode, AbdMode::DoubleTeamDs);
        assert_eq!(agreed[0].m.abd_chip_cap, Some(5));
        assert_eq!(agreed[1].m.abd_chip_cap, Some(5));
        assert_eq!(agreed[1].m.abd_mode, AbdMode::DoubleTeamDs);
        let start0 = agreed[0].set.start();
        let start1 = agreed[1].set.start();
        assert_eq!(start0.digest(), start1.digest());
        assert_ne!(start0.setup.settings.effects & saito_battle::setup::effects::ABD_DS, 0);
    }

    #[test]
    fn cs_prob_fix_wire_roundtrip_validation_and_lobby_sync() {
        use saito_match::CsProbFix;
        let exe4 = saito_match::testing::exe4_content();
        let exe5 = saito_match::testing::exe5_content();
        let exe6 = saito_match::testing::exe6_content();
        let rules4 = Rulesets::of(&exe4, "exe4").unwrap();
        let rules5 = Rulesets::of(&exe5, "exe5").unwrap();
        let rules6 = Rulesets::of(&exe6, "exe6").unwrap();

        // EXE6 supports 13-bit mask (0x1FFF).
        let base6 = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone());
        let base6_bytes = base6.to_bytes(&exe6);
        assert_eq!(Settings::from_bytes(&exe6, &rules6, &base6_bytes).unwrap(), base6);
        for fix in [CsProbFix::from_bits(0x1040), CsProbFix::all("exe6")] {
            let mut s = base6.clone();
            s.cs_prob_fix = fix;
            let bytes = s.to_bytes(&exe6);
            assert_eq!(bytes.len(), base6_bytes.len() + 3, "three-byte trailer for {fix:?}");
            assert_eq!(Settings::from_bytes(&exe6, &rules6, &bytes).unwrap(), s);
        }

        // EXE5 rejects EXE6-only bits; EXE4 rejects any non-zero bit.
        let mut bad5 = Settings::new("exe5", TRIPLE_BATTLE, rules5.presets[0].clone());
        bad5.cs_prob_fix = CsProbFix::all("exe6");
        assert!(Settings::from_bytes(&exe5, &rules5, &bad5.to_bytes(&exe5)).is_err());
        let mut bad4 = Settings::new("exe4", TRIPLE_BATTLE, rules4.presets[0].clone());
        bad4.cs_prob_fix = CsProbFix::from_bits(1);
        assert!(Settings::from_bytes(&exe4, &rules4, &bad4.to_bytes(&exe4)).is_err());

        // Host syncs custom cs_prob_fix to joiner in EXE6 lobby and propagates it to RoundSetup.
        let now = Instant::now();
        let rules6 = Arc::new(rules6);
        let builds6 = saito_match::build::Builds::of(&exe6, "exe6").unwrap();
        let side6 = builds6.new_build(&exe6, &builds6.groups[0].id).unwrap();
        let custom = CsProbFix::from_bits(0x1040); // CS即死 + CS芯片破坏
        let mut host_settings = base6.clone();
        host_settings.cs_prob_fix = custom;
        let mut lobbies = [
            Lobby::new(Role::Host, &exe6, rules6.clone(), host_settings, side6.clone(), 101, Duration::from_secs(10)),
            Lobby::new(Role::Join, &exe6, rules6.clone(), base6, side6, 202, Duration::from_secs(10)),
        ];
        run(&mut lobbies, now, 4, &mut |_, _| {});
        assert_eq!(lobbies[1].settings().cs_prob_fix, custom, "joiner adopts host cs_prob_fix");
        assert!(!lobbies[1].set_cs_prob_fix(CsProbFix::NONE), "joiner cannot change cs_prob_fix");
        assert!(lobbies[0].set_ready(true));
        assert!(lobbies[1].set_ready(true));
        run(&mut lobbies, now, 20, &mut |_, _| {});
        load(&mut lobbies, now);
        let agreed = [0, 1].map(|i| started(&mut lobbies[i], now));
        assert_eq!(agreed[0].m.cs_prob_fix, custom);
        assert_eq!(agreed[1].m.cs_prob_fix, custom);
        let start0 = agreed[0].set.start();
        let start1 = agreed[1].set.start();
        assert_eq!(start0.digest(), start1.digest());
        assert_eq!(start0.setup.cs_prob_fix, custom.bits() as u32);
    }

    #[test]
    fn exe5ds_sun_and_shout_wire_roundtrip_and_lobby_sync() {
        let exe5 = saito_match::testing::exe5_content();
        let exe6 = saito_match::testing::exe6_content();
        let rules5 = Rulesets::of(&exe5, "exe5").unwrap();
        let rules6 = Rulesets::of(&exe6, "exe6").unwrap();

        let senior_5ds = rules5.preset("senior_5ds").unwrap().clone();
        let senior_gba = rules5.preset("senior").unwrap().clone();
        let base5 = Settings::new("exe5", TRIPLE_BATTLE, senior_5ds);
        let base5_bytes = base5.to_bytes(&exe5);
        assert_eq!(Settings::from_bytes(&exe5, &rules5, &base5_bytes).unwrap(), base5);

        let mut indoor_max = base5.clone();
        indoor_max.sun_enabled = false;
        indoor_max.ds_shout_max_only = true;
        let bytes = indoor_max.to_bytes(&exe5);
        assert_eq!(bytes.len(), base5_bytes.len() + 2, "0x43 + 0x44 trailers");
        assert_eq!(Settings::from_bytes(&exe5, &rules5, &bytes).unwrap(), indoor_max);

        // EXE6 rejects raw 0x43 and 0x44 tags.
        let base6_bytes = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone()).to_bytes(&exe6);
        for tag in [0x43u8, 0x44u8] {
            let mut tampered = base6_bytes.clone();
            tampered.push(tag);
            assert!(Settings::from_bytes(&exe6, &rules6, &tampered).is_err(), "exe6 must reject tag {tag:#04x}");
        }

        // Host syncs Indoor + Always-Max Shout under senior_5ds to joiner and propagates effects bits.
        let now = Instant::now();
        let rules5 = Arc::new(rules5);
        let builds5 = saito_match::build::Builds::of(&exe5, "exe5").unwrap();
        let side5 = builds5.new_build(&exe5, &builds5.groups[0].id).unwrap();
        let mut lobbies = [
            Lobby::new(Role::Host, &exe5, rules5.clone(), indoor_max.clone(), side5.clone(), 101, Duration::from_secs(10)),
            Lobby::new(Role::Join, &exe5, rules5.clone(), base5, side5.clone(), 202, Duration::from_secs(10)),
        ];
        run(&mut lobbies, now, 4, &mut |_, _| {});
        assert!(!lobbies[1].settings().sun_enabled, "joiner adopts sun_enabled=false");
        assert!(lobbies[1].settings().ds_shout_max_only, "joiner adopts ds_shout_max_only=true");
        assert!(!lobbies[1].set_sun_enabled(true), "joiner cannot change sun_enabled");
        assert!(!lobbies[1].set_ds_shout_max_only(false), "joiner cannot change ds_shout_max_only");
        assert!(lobbies[0].set_ready(true));
        assert!(lobbies[1].set_ready(true));
        run(&mut lobbies, now, 20, &mut |_, _| {});
        load(&mut lobbies, now);
        let agreed = [0, 1].map(|i| started(&mut lobbies[i], now));
        assert!(!agreed[0].m.sun_enabled && !agreed[1].m.sun_enabled);
        assert!(agreed[0].m.ds_shout_enabled && agreed[1].m.ds_shout_enabled);
        assert!(agreed[0].m.ds_shout_max_only && agreed[1].m.ds_shout_max_only);
        let start0 = agreed[0].set.start();
        let start1 = agreed[1].set.start();
        assert_eq!(start0.digest(), start1.digest());
        let fx = start0.setup.settings.effects;
        assert_ne!(fx & saito_battle::setup::effects::NO_SUN, 0);
        assert_ne!(fx & saito_battle::setup::effects::DS_SHOUT, 0);
        assert_ne!(fx & saito_battle::setup::effects::DS_SHOUT_MAX_ONLY, 0);

        // Under pure GBA ruleset (allow_ds = false), DS_SHOUT stays disabled even if ds_shout_max_only is set.
        let mut gba_settings = Settings::new("exe5", TRIPLE_BATTLE, senior_gba);
        gba_settings.ds_shout_max_only = true;
        let (set_gba, m_gba) = crate::netplay::netplay_setup(&exe5, 42, &gba_settings, [side5.clone(), side5]).unwrap();
        assert!(!m_gba.ds_shout_enabled);
        assert!(!m_gba.ds_shout_max_only);
        let gba_fx = set_gba.start().setup.settings.effects;
        assert_eq!(gba_fx & saito_battle::setup::effects::DS_SHOUT, 0);
        assert_eq!(gba_fx & saito_battle::setup::effects::DS_SHOUT_MAX_ONLY, 0);
    }

    #[test]
    fn exe3_dimming_counter_syncs_in_lobby_and_propagates_effects() {
        use saito_battle::setup::effects;
        use saito_match::DimmingCounterMode;

        let exe3 = saito_match::testing::exe3_content();
        let exe6 = saito_match::testing::exe6_content();
        let rules3 = Rulesets::of(&exe3, "exe3").unwrap();
        let rules6 = Rulesets::of(&exe6, "exe6").unwrap();

        let base3 = Settings::new("exe3", TRIPLE_BATTLE, rules3.presets[0].clone());
        assert_eq!(base3.dimming_counter, DimmingCounterMode::TimingGuard);
        let base3_bytes = base3.to_bytes(&exe3);
        assert_eq!(Settings::from_bytes(&exe3, &rules3, &base3_bytes).unwrap(), base3);

        for mode in [DimmingCounterMode::CutIn, DimmingCounterMode::Both] {
            let mut s = base3.clone();
            s.dimming_counter = mode;
            let bytes = s.to_bytes(&exe3);
            assert_eq!(bytes.len(), base3_bytes.len() + 2, "0x45 + mode trailer");
            assert_eq!(Settings::from_bytes(&exe3, &rules3, &bytes).unwrap(), s);
        }

        // EXE6 rejects raw 0x45 tag.
        let mut tampered6 = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone()).to_bytes(&exe6);
        tampered6.extend_from_slice(&[0x45, 1]);
        assert!(Settings::from_bytes(&exe6, &rules6, &tampered6).is_err(), "exe6 must reject tag 0x45");

        // Host proposes Both -> joiner adopts Both -> joiner cannot change -> agreed match sets TIMING_GUARD without NO_CUT_IN.
        let now = Instant::now();
        let rules3 = Arc::new(rules3);
        let builds3 = saito_match::build::Builds::of(&exe3, "exe3").unwrap();
        let side3 = builds3.new_build(&exe3, &builds3.groups[0].id).unwrap();
        let mut host_settings = base3.clone();
        host_settings.dimming_counter = DimmingCounterMode::Both;
        let mut lobbies = [
            Lobby::new(Role::Host, &exe3, rules3.clone(), host_settings, side3.clone(), 111, Duration::from_secs(10)),
            Lobby::new(Role::Join, &exe3, rules3.clone(), base3, side3, 222, Duration::from_secs(10)),
        ];
        run(&mut lobbies, now, 4, &mut |_, _| {});
        assert_eq!(lobbies[1].settings().dimming_counter, DimmingCounterMode::Both, "joiner adopts Both");
        assert!(!lobbies[1].set_dimming_counter(DimmingCounterMode::CutIn), "joiner cannot change dimming_counter");
        assert!(lobbies[0].set_ready(true));
        assert!(lobbies[1].set_ready(true));
        run(&mut lobbies, now, 20, &mut |_, _| {});
        load(&mut lobbies, now);
        let agreed = [0, 1].map(|i| started(&mut lobbies[i], now));
        assert_eq!(agreed[0].m.dimming_counter, DimmingCounterMode::Both);
        assert_eq!(agreed[1].m.dimming_counter, DimmingCounterMode::Both);
        let start0 = agreed[0].set.start();
        let start1 = agreed[1].set.start();
        assert_eq!(start0.digest(), start1.digest());
        let fx = start0.setup.settings.effects;
        assert_ne!(fx & effects::TIMING_GUARD, 0);
        assert_eq!(fx & effects::NO_CUT_IN, 0);
    }

    #[test]
    fn exe2_cut_in_syncs_in_lobby_and_propagates_effects() {
        use saito_battle::setup::effects;

        let exe2 = saito_match::testing::exe2_content();
        let exe6 = saito_match::testing::exe6_content();
        let rules2 = Rulesets::of(&exe2, "exe2").unwrap();
        let rules6 = Rulesets::of(&exe6, "exe6").unwrap();

        let base2 = Settings::new("exe2", TRIPLE_BATTLE, rules2.presets[0].clone());
        assert!(!base2.cut_in_enabled, "EXE2 defaults to Original (Cut-In off)");
        let base2_bytes = base2.to_bytes(&exe2);
        assert_eq!(Settings::from_bytes(&exe2, &rules2, &base2_bytes).unwrap(), base2);

        let mut enabled2 = base2.clone();
        enabled2.cut_in_enabled = true;
        let on_bytes = enabled2.to_bytes(&exe2);
        assert_eq!(on_bytes.len(), base2_bytes.len() + 1, "0x4B trailer");
        assert_eq!(Settings::from_bytes(&exe2, &rules2, &on_bytes).unwrap(), enabled2);

        // EXE6 rejects raw 0x4B tag.
        let mut tampered6 = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone()).to_bytes(&exe6);
        tampered6.push(0x4B);
        assert!(Settings::from_bytes(&exe6, &rules6, &tampered6).is_err(), "exe6 must reject tag 0x4B");

        // Host proposes Cut-In on -> joiner adopts -> joiner cannot change -> agreed match clears NO_CUT_IN.
        let now = Instant::now();
        let rules2 = Arc::new(rules2);
        let builds2 = saito_match::build::Builds::of(&exe2, "exe2").unwrap();
        let side2 = builds2.new_build(&exe2, "").unwrap();
        let mut lobbies = [
            Lobby::new(Role::Host, &exe2, rules2.clone(), enabled2, side2.clone(), 111, Duration::from_secs(10)),
            Lobby::new(Role::Join, &exe2, rules2.clone(), base2.clone(), side2.clone(), 222, Duration::from_secs(10)),
        ];
        run(&mut lobbies, now, 4, &mut |_, _| {});
        assert!(lobbies[1].settings().cut_in_enabled, "joiner adopts cut_in_enabled");
        assert!(!lobbies[1].set_cut_in_enabled(false), "joiner cannot change cut_in_enabled");
        assert!(lobbies[0].set_ready(true));
        assert!(lobbies[1].set_ready(true));
        run(&mut lobbies, now, 20, &mut |_, _| {});
        load(&mut lobbies, now);
        let agreed = [0, 1].map(|i| started(&mut lobbies[i], now));
        assert!(agreed[0].m.cut_in_enabled && agreed[1].m.cut_in_enabled);
        let fx_on = agreed[0].set.start().setup.settings.effects;
        assert_eq!(fx_on & effects::NO_CUT_IN, 0);

        // Default (Original) sets NO_CUT_IN.
        let (set_off, m_off) = crate::netplay::netplay_setup(&exe2, 42, &base2, [side2.clone(), side2]).unwrap();
        assert!(!m_off.cut_in_enabled);
        assert_ne!(set_off.start().setup.settings.effects & effects::NO_CUT_IN, 0);
    }

    #[test]
    fn exe3_stage_weight_class_syncs_in_lobby_and_selects_pools() {
        use saito_match::StageWeightClass;

        let exe3 = saito_match::testing::exe3_content();
        let exe6 = saito_match::testing::exe6_content();
        let rules3 = Rulesets::of(&exe3, "exe3").unwrap();
        let rules6 = Rulesets::of(&exe6, "exe6").unwrap();

        let base3 = Settings::new("exe3", TRIPLE_BATTLE, rules3.presets[0].clone());
        assert_eq!(base3.stage_weight_class, StageWeightClass::TriBattle);
        let base3_bytes = base3.to_bytes(&exe3);
        assert_eq!(Settings::from_bytes(&exe3, &rules3, &base3_bytes).unwrap(), base3);

        for mode in [StageWeightClass::Light, StageWeightClass::Middle, StageWeightClass::Heavy, StageWeightClass::All] {
            let mut s = base3.clone();
            s.stage_weight_class = mode;
            let bytes = s.to_bytes(&exe3);
            assert_eq!(bytes.len(), base3_bytes.len() + 2, "0x49 + mode trailer");
            assert_eq!(Settings::from_bytes(&exe3, &rules3, &bytes).unwrap(), s);
        }

        // EXE6 rejects raw 0x49 tag.
        let mut tampered6 = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone()).to_bytes(&exe6);
        tampered6.extend_from_slice(&[0x49, 2]);
        assert!(Settings::from_bytes(&exe6, &rules6, &tampered6).is_err(), "exe6 must reject tag 0x49");

        // Host proposes Heavy -> joiner adopts Heavy -> joiner cannot change -> all agreed rounds come from heavy-*.
        let now = Instant::now();
        let rules3 = Arc::new(rules3);
        let builds3 = saito_match::build::Builds::of(&exe3, "exe3").unwrap();
        let side3 = builds3.new_build(&exe3, &builds3.groups[0].id).unwrap();
        let mut host_settings = base3.clone();
        host_settings.stage_weight_class = StageWeightClass::Heavy;
        let mut lobbies = [
            Lobby::new(Role::Host, &exe3, rules3.clone(), host_settings, side3.clone(), 111, Duration::from_secs(10)),
            Lobby::new(Role::Join, &exe3, rules3.clone(), base3, side3, 222, Duration::from_secs(10)),
        ];
        run(&mut lobbies, now, 4, &mut |_, _| {});
        assert_eq!(lobbies[1].settings().stage_weight_class, StageWeightClass::Heavy, "joiner adopts Heavy");
        assert!(!lobbies[1].set_stage_weight_class(StageWeightClass::Light), "joiner cannot change stage_weight_class");
        assert!(lobbies[0].set_ready(true));
        assert!(lobbies[1].set_ready(true));
        run(&mut lobbies, now, 20, &mut |_, _| {});
        load(&mut lobbies, now);
        let agreed = [0, 1].map(|i| started(&mut lobbies[i], now));
        assert_eq!(agreed[0].m.stage_weight_class, StageWeightClass::Heavy);
        assert_eq!(agreed[1].m.stage_weight_class, StageWeightClass::Heavy);
        for r in &agreed[0].m.rounds {
            let key = saito_match::ids::local(&exe3.defs.stage(r.stage.unwrap()).key);
            assert!(key.starts_with("heavy-"), "agreed round stage must be heavy-*, got {key}");
        }
    }

    #[test]
    fn exe3_presets_wire_roundtrip_and_match_effects() {
        use saito_battle::setup::{PaLimit, effects};

        let exe3 = saito_match::testing::exe3_content();
        let rules3 = Arc::new(Rulesets::of(&exe3, "exe3").unwrap());
        let builds3 = saito_match::build::Builds::of(&exe3, "exe3").unwrap();
        let side3 = builds3.new_build(&exe3, "white").unwrap();

        for (preset_id, want_fb, want_pa) in [
            ("unrestricted", false, PaLimit::Default),
            ("foldrbak_once", true, PaLimit::Default),
            ("official", true, PaLimit::OnceTotal),
            ("jp", true, PaLimit::OnceEach),
        ] {
            let preset = rules3.preset(preset_id).unwrap().clone();
            let s = Settings::new("exe3", TRIPLE_BATTLE, preset);
            let bytes = s.to_bytes(&exe3);
            let decoded = Settings::from_bytes(&exe3, &rules3, &bytes).unwrap();
            assert_eq!(decoded.ruleset.name, RulesetName::Preset(preset_id.to_string()), "{preset_id} must match preset name via named_here");
            assert_eq!(decoded, s, "{preset_id}");
            let (set, m) = crate::netplay::netplay_setup(&exe3, 42, &decoded, [side3.clone(), side3.clone()]).unwrap();
            assert_eq!((m.foldrbak_once, m.pa_limit), (want_fb, want_pa), "{preset_id}");
            let fx = set.start().setup.settings.effects;
            assert_eq!(fx & effects::FOLDRBAK_ONCE != 0, want_fb, "{preset_id}");
            assert_eq!(effects::pa_limit(fx), want_pa, "{preset_id}");
        }
    }

    #[test]
    fn tournament_intro_syncs_in_lobby_and_binary_across_all_games() {
        use saito_battle::setup::{TournamentIntroMode, effects};

        let exe3 = saito_match::testing::exe3_content();
        let exe4 = saito_match::testing::exe4_content();
        let exe5 = saito_match::testing::exe5_content();
        let exe6 = saito_match::testing::exe6_content();

        for (game, content) in [("exe3", &exe3), ("exe4", &exe4), ("exe5", &exe5), ("exe6", &exe6)] {
            let rules = Arc::new(Rulesets::of(content, game).unwrap());
            let builds = saito_match::build::Builds::of(content, game).unwrap();
            let side = builds.new_build(content, &builds.groups[0].id).unwrap();
            let base = Settings::new(game, TRIPLE_BATTLE, rules.presets[0].clone());
            let base_bytes = base.to_bytes(content);

            for mode in [TournamentIntroMode::Off, TournamentIntroMode::Auto, TournamentIntroMode::On] {
                let mut s = base.clone();
                s.tournament_intro = mode;
                let bytes = s.to_bytes(content);
                if mode == TournamentIntroMode::Off {
                    assert_eq!(bytes.len(), base_bytes.len(), "{game}: Off omits 0x4A trailer");
                } else {
                    assert_eq!(bytes.len(), base_bytes.len() + 2, "{game}: {mode:?} appends 0x4A + mode");
                }
                let decoded = Settings::from_bytes(content, &rules, &bytes).unwrap();
                assert_eq!(decoded, s, "{game}: lobby roundtrip for {mode:?}");

                let (set, m) = crate::netplay::netplay_setup(content, 42, &decoded, [side.clone(), side.clone()]).unwrap();
                assert_eq!(m.tournament_intro, mode, "{game}: Match::tournament_intro");
                let fx = set.start().setup.settings.effects;
                assert_eq!(effects::tournament_intro(fx), mode, "{game}: BattleSettings effects");

                let m_bytes = saito_match::binary::match_bytes(content, &m).unwrap();
                let m_back = saito_match::binary::read_match(content, &m_bytes).unwrap();
                assert_eq!(m_back.tournament_intro, mode, "{game}: binary match roundtrip");
            }
        }

        // Full Host -> Joiner lobby handshake syncs TournamentIntroMode::On on EXE6 and blocks joiner override.
        let now = Instant::now();
        let rules6 = Arc::new(Rulesets::of(&exe6, "exe6").unwrap());
        let builds6 = saito_match::build::Builds::of(&exe6, "exe6").unwrap();
        let side6 = builds6.new_build(&exe6, &builds6.groups[0].id).unwrap();
        let base6 = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone());
        let mut host6 = base6.clone();
        host6.tournament_intro = TournamentIntroMode::On;
        let mut lobbies = [
            Lobby::new(Role::Host, &exe6, rules6.clone(), host6, side6.clone(), 101, Duration::from_secs(10)),
            Lobby::new(Role::Join, &exe6, rules6.clone(), base6, side6, 202, Duration::from_secs(10)),
        ];
        run(&mut lobbies, now, 4, &mut |_, _| {});
        assert_eq!(lobbies[1].settings().tournament_intro, TournamentIntroMode::On);
        assert!(!lobbies[1].set_tournament_intro(TournamentIntroMode::Off), "joiner cannot change tournament_intro");
        assert!(lobbies[0].set_ready(true));
        assert!(lobbies[1].set_ready(true));
        run(&mut lobbies, now, 20, &mut |_, _| {});
        load(&mut lobbies, now);
        let agreed = [0, 1].map(|i| started(&mut lobbies[i], now));
        assert_eq!(agreed[0].m.tournament_intro, TournamentIntroMode::On);
        assert_eq!(agreed[1].m.tournament_intro, TournamentIntroMode::On);
    }

    /// S-213 & S-222: lobby wire codec round-trips custom Regular MB, EXE6 Tag MB, and EXE5 Dark chip limits.
    #[test]
    fn custom_limits_regular_tag_and_dark_roundtrip_over_wire() {
        let exe5 = saito_match::testing::exe5_content();
        let rules5 = Rulesets::of(&exe5, "exe5").unwrap();
        let mut s5 = Settings::new("exe5", TRIPLE_BATTLE, rules5.presets[0].clone());
        s5.ruleset.name = saito_match::ruleset::Name::Theirs;
        s5.ruleset.limits.regular_mb = Some(32);
        s5.ruleset.limits.dark_copies = Some(2);
        s5.ruleset.limits.dark_total = Some(5);
        let bytes5 = s5.to_bytes(&exe5);
        let decoded5 = Settings::from_bytes(&exe5, &rules5, &bytes5).unwrap();
        assert_eq!(decoded5.ruleset.limits, s5.ruleset.limits);

        let exe6 = saito_match::testing::exe6_content();
        let rules6 = Rulesets::of(&exe6, "exe6").unwrap();
        let mut s6 = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone());
        s6.ruleset.name = saito_match::ruleset::Name::Theirs;
        s6.ruleset.limits.regular_mb = Some(99);
        s6.ruleset.limits.tag_mb = Some(120);
        let bytes6 = s6.to_bytes(&exe6);
        let decoded6 = Settings::from_bytes(&exe6, &rules6, &bytes6).unwrap();
        assert_eq!(decoded6.ruleset.limits, s6.ruleset.limits);
    }

    #[test]
    fn modern_mode_syncs_and_never_leaks_presets_over_wire() {
        let exe6 = saito_match::testing::exe6_content();
        let rules6 = Arc::new(Rulesets::of(&exe6, "exe6").unwrap());
        let builds6 = saito_match::build::Builds::of(&exe6, "exe6").unwrap();
        let side6 = builds6.new_build(&exe6, &builds6.groups[0].id).unwrap();

        let base = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone());
        assert!(!base.modern_mode, "new lobbies must always default to Classic Only");
        let base_bytes = base.to_bytes(&exe6);
        let mut enabled = base.clone();
        enabled.modern_mode = true;
        let on_bytes = enabled.to_bytes(&exe6);
        assert_eq!(on_bytes.len(), base_bytes.len() + 1, "0x4C trailer");
        assert_eq!(Settings::from_bytes(&exe6, &rules6, &on_bytes).unwrap(), enabled);
        assert!(!Settings::from_bytes(&exe6, &rules6, &base_bytes).unwrap().modern_mode);

        // Classic room forces modern_players = [false, false] even if a peer sets my_modern = true.
        let now = Instant::now();
        let mut classic = [
            Lobby::new(Role::Host, &exe6, rules6.clone(), base.clone(), side6.clone(), 1, Duration::from_secs(10)),
            Lobby::new(Role::Join, &exe6, rules6.clone(), base.clone(), side6.clone(), 2, Duration::from_secs(10)),
        ];
        classic[0].set_modern_active(true);
        classic[1].set_modern_active(true);
        assert!(!classic[0].my_modern_active());
        assert!(!classic[1].their_modern_active());
        assert!(classic[0].set_ready(true) && classic[1].set_ready(true));
        run(&mut classic, now, 20, &mut |_, _| {});
        load(&mut classic, now);
        let agreed_classic = [0, 1].map(|i| started(&mut classic[i], now));
        assert_eq!(agreed_classic[0].modern_players, [false, false]);
        assert_eq!(agreed_classic[1].modern_players, [false, false]);

        // Host enables modern_mode: joiner sees host's toggle, joiner cannot override it, and per-peer M flags sync cleanly.
        let mut modern = [
            Lobby::new(Role::Host, &exe6, rules6.clone(), base.clone(), side6.clone(), 3, Duration::from_secs(10)),
            Lobby::new(Role::Join, &exe6, rules6.clone(), base, side6, 4, Duration::from_secs(10)),
        ];
        assert!(!modern[1].set_modern_mode(true), "joiner cannot toggle modern_mode");
        assert!(modern[0].set_modern_mode(true));
        modern[1].set_modern_active(true);
        let mut wire_dump = Vec::new();
        run(&mut modern, now, 8, &mut |_, d| wire_dump.extend_from_slice(d));
        assert!(modern[1].settings().modern_mode);
        assert!(!modern[0].my_modern_active());
        assert!(modern[0].their_modern_active());
        assert!(modern[1].my_modern_active());
        assert!(!modern[1].their_modern_active());
        let text = String::from_utf8_lossy(&wire_dump);
        assert!(!text.contains("varswrd") && !text.contains("sonicbom") && !text.contains("neovari"));

        assert!(modern[0].set_ready(true) && modern[1].set_ready(true));
        run(&mut modern, now, 20, &mut |_, _| {});
        load(&mut modern, now);
        let agreed_modern = [0, 1].map(|i| started(&mut modern[i], now));
        assert_eq!(agreed_modern[0].modern_players, [false, true]);
        assert_eq!(agreed_modern[1].modern_players, [false, true]);
    }
}
