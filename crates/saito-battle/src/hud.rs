//! The parts of the battle HUD that gate simulation: the custom gauge and
//! the banner lifetime. Drawing is left to the frontend.

use crate::content::BannerId;
use saito_content_api::ChipHandle;
use crate::setup::GaugeSpeed;

/// BR4J 0x080155C8. The gauge color, chime and chip frames change together.
pub fn operation_gauge_level(value: u16) -> usize {
    [0x1500, 0x2A00, CustomGauge::FULL].partition_point(|&cost| cost <= value)
}

/// The custom gauge: one per battle, shared by both players.
#[derive(Clone, Debug, Hash)]
pub struct CustomGauge {
    /// 0..=FULL.
    pub value: u16,
    /// Added per tick while filling.
    pub rate: u16,
    /// Whether the gauge task runs (off while the custom screen is up and
    /// after the round is decided).
    pub enabled: bool,
}

impl CustomGauge {
    pub const FULL: u16 = 0x4000;

    pub fn new() -> CustomGauge {
        CustomGauge { value: 0, rate: 0x20, enabled: false }
    }

    /// Fill rate from both players' gauge speeds.
    pub fn rate_for(speed0: GaugeSpeed, speed1: GaugeSpeed) -> u16 {
        const RATES: [u16; 9] = [0x20, 0x40, 0x10, 0x40, 0x40, 0x20, 0x10, 0x20, 0x10];
        RATES[3 * speed1 as usize + speed0 as usize]
    }
}

/// A banner's life: slide in, hold, slide out, then clear, each step's
/// ticks its game's (`BannerSteps`: EXE6's 5, 0x30 and 5). Flow code waits
/// on banners, so their lifetime is simulation state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Banner {
    pub active: bool,
    /// 0 slide-in, 4 hold, 8 slide-out, 0xC finished, 0x10 DS animation.
    pub step: u8,
    pub timer: u8,
    /// Stays up until removed instead of sliding out.
    pub holds: bool,
    /// Its steps' ticks, its game's (the rules' `effects.banner`); none
    /// before a banner first shows or for the separately polled DS task.
    pub steps: Option<crate::content::BannerSteps>,
    /// Which banner is showing (presentation only).
    pub id: Option<BannerId>,
    /// A telop's text (presentation only).
    pub telop: Option<Telop>,
}

/// What a dimming controller's telop will say of its chip (the
/// controller's +0x30 and +0x32, and its damage). Presentation only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TelopChip {
    /// None: the controller's chip field held none (the game's 0).
    pub chip: Option<ChipHandle>,
    /// The Atk+ / cross bonus.
    pub bonus: u16,
    /// The controller's damage, when it isn't in the object's `damage`
    /// (the engine's navi chip controller keeps its damage word apart).
    pub damage: Option<u16>,
    /// Centered across the top of the screen instead of in the user's half
    /// (EXE3 banner 0x0F, e.g. Dim 0x10 `Restock` / `シカケホジュウ`).
    pub centered: bool,
}

/// NumberMan DieBomb 2-line formula banner (`AREJ 0x08017DF8` / `B6XJ 0x0206AB38`).
/// Presentation only; shown for 90 ticks after the die lands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DieBombBanner {
    pub mult: u16,
    pub roll: u8,
    pub total: u16,
}

/// What a telop says (`sub_801E792`'s arguments for banners 0x4C and
/// 0x50): the chip's name and, for a chip whose damage shows, the damage
/// and the bonus. Presentation only; what each player is shown is
/// [`Battle::telop_for`](crate::Battle::telop_for).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Telop {
    /// The side whose chip it is.
    pub side: u8,
    /// The chip named. None: the controller's telop names a chip the
    /// engine wasn't told (a dimming content starts itself).
    pub chip: Option<ChipHandle>,
    /// The controller's damage (0: none shown).
    pub damage: u16,
    /// The damage word's double flag: "x2" after the numbers.
    pub doubled: bool,
    /// The bonus shown as "+N" after the damage (0: none shown).
    pub bonus: u16,
    pub hidden: TelopHidden,
    /// Centered across the top of the screen instead of in `side`'s half.
    pub centered: bool,
    /// Synthetic "Escape" telop used for disconnect/forfeit sequences across all games.
    pub escape: bool,
}

/// What a player's console shows of their own navi's chips: the icons over
/// the navi (HUD draw task 1) and the chip name window at the bottom left
/// (task 6), as the navis' and the flow's HUD calls turn them on and off
/// (`sub_801DA48`, `sub_801DACC`). Presentation only: the engine keeps one
/// for each side, since each player's console shows its own.
///
/// The custom screen's close starts the window's task with the icons' in
/// every game: the next chip's name shows from the screens' exchange,
/// through the turn's banner, and on until something hides it; a navi that
/// doesn't decide at once keeps it meanwhile (one in the middle of a step
/// as its screen opened, a driven navi's; EXE4's soul change as the fight
/// starts, 0x080EBA44). EXE4's and EXE5's closes do it in both regions
/// (0x0801E9D8 calling 0x08015B54; 0x08023128), and EXE6's Japanese games'
/// (`sub_8026DC4` calling `sub_801E012`, task 0x40). The US EXE6 games'
/// close starts the icons alone, and their name waits for the navi's first
/// decision: saito's EXE6 follows its Japanese games here, so that the
/// three games have one behavior (the user, 2026-10-12: a named exception
/// to the US games' behavior where the releases' differ).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChipHud {
    pub icons: bool,
    pub window: bool,
    /// The window is on by the custom screen's close alone: its navi
    /// hasn't decided since, and nothing has hidden it. (What a US EXE6
    /// console doesn't show: the renderer marks it for a frame comparison
    /// with one, `chip-window-at-close`. Nothing else reads it.)
    pub from_close: bool,
    /// The console's chip-icon table has the opponent's navi too (EXE5's
    /// SearchSoul's status reset adds it in a link battle, 0x08011C0C; any
    /// status reset takes it out again, 0x08011B20's part, EXE6's
    /// `sub_80144C0`'s).
    pub opponent: bool,
}

/// The HUD parts a chip's effect hides while it plays (`sub_801DACC`, and
/// `sub_801DA48` showing them again): the Gregar and Falzar chips' hide the
/// custom gauge and the emotion window (draw tasks 4 and 14; with each side's
/// own gauge, battle flag 0x40, 17 and 14). Presentation only: each console
/// runs the same calls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HudHidden {
    /// The custom gauge (draw task 4, `sub_801C4E4`).
    pub gauge: bool,
    /// The emotion window (draw task 14, `sub_801CDEC`).
    pub emotion_window: bool,
    /// The own-gauges mode's gauge, drawn by its levels (draw task
    /// 17, `sub_801C640`).
    pub level_gauge: bool,
    /// The HP box (draw task 7, `sub_801C840`: EXE5's dark MegaMan's last
    /// stand hides it). Its drawing only: its low-HP alarm sounds on.
    pub hp_box: bool,
    /// The "????" of the sides' defensive chips (draw task 10,
    /// `sub_801C984`). A message hides them while it shows, and its end
    /// shows them again unless the battle is over by then (`sub_801E1A4`;
    /// EXE4's 0x08015CAA): then they stay hidden, until a custom screen
    /// opens.
    pub defensive_marks: bool,
}

/// A warning marker on a console's HUD for one tick (`sub_800AE90`: a
/// blinking arrow): over the custom gauge (`at` none), or over a place on
/// the field, which the console projects. Presentation only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Warning {
    pub at: Option<crate::object::Vec3>,
}

/// What the HUD's message line says (the game's text script for it has
/// more: the multiple deletions of virus battles).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Message {
    /// "COUNTER HIT!" (`sub_801E270`).
    CounterHit,
}

/// A message every console shows for a second (HUD task bit 8).
/// Presentation only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MessageLine {
    pub message: Message,
    /// HUD ticks left of its `SHOWN_TICKS`.
    pub ticks: u8,
}

impl MessageLine {
    /// How long a message shows.
    pub const SHOWN_TICKS: u8 = 0x3C;
}

/// An HP number a console's HUD shows under an object (`sub_801DC7C`: one
/// of the four places of `byte_203EB50`, HUD task bit 2): the opponent's
/// navi's, LilBoiler's. Presentation only; the number rolls toward the
/// object's HP as the frontend draws it (`sub_801C168`), and the place is
/// free again once the object's HP is 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HpNumber {
    pub object: crate::object::ObjectRef,
    /// Pixels from where the HUD projects the object's position (+4, +5).
    pub dx: i8,
    pub dy: i8,
    /// The object's HP when the number was asked for: where it starts
    /// rolling (+2).
    pub hp: u16,
    /// It shows the damage taken (max HP less HP) instead, without
    /// centering its digits (flags 0x18, which the original gives
    /// LilBoiler's NameID and its training viruses').
    pub damage: bool,
}

impl HpNumber {
    /// How many objects a console's HUD numbers.
    pub const PLACES: usize = 4;
}

/// A chip a player just used, as the other player's console names it for
/// the rules' `effects.used_chip_ticks` (`sub_801EB18`; HUD task bit 16):
/// any chip but a cut-in chip, whose telop both see. Presentation only;
/// what a player is shown is
/// [`Battle::used_chip_for`](crate::Battle::used_chip_for).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UsedChip {
    pub chip: ChipHandle,
    /// The attack's damage, for a chip whose damage shows (0: none shown).
    pub damage: u16,
    /// The damage word's double flag: "x2" after the numbers.
    pub doubled: bool,
    /// The bonus shown as "+N" after the damage (0: none shown).
    pub bonus: u16,
    /// HUD ticks left of its showing.
    pub ticks: u8,
}

/// Who sees "????" for a telop's chip (`sub_800BBA8`, the trap chips).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TelopHidden {
    /// Both players see the chip.
    #[default]
    No,
    /// The other player sees "????".
    FromOpponent,
    /// Both players see "????".
    FromBoth,
}

/// `sub_801E754`: what the flow sees of the banner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BannerStatus {
    Done,
    Showing,
    /// A holding banner, up until removed.
    Holding,
}

impl Banner {
    // This task is polled by the fight before it checks for completion. It
    // has no generic BannerSteps, so the later HUD tick leaves it alone.
    const DS_ANIMATION: u8 = 0x10;
    const DS_FIRST_DRAW: u8 = 2;
    const DS_DRAW_TICKS: u8 = 60 + 8;

    pub(crate) fn start_ds(&mut self, id: BannerId) -> bool {
        if self.active {
            return false;
        }
        *self = Banner { active: true, step: Self::DS_ANIMATION, id: Some(id), ..Self::default() };
        true
    }

    /// B6XJ OV0 0x0206A7EC. Display loads the graphics, poll 1 initializes
    /// the affine slot, polls 2..=69 draw it and poll 70 frees it.
    pub(crate) fn poll_ds(&mut self) {
        if self.active && self.step == Self::DS_ANIMATION {
            self.timer += 1;
            if self.timer == Self::DS_FIRST_DRAW + Self::DS_DRAW_TICKS {
                *self = Self::default();
            }
        }
    }

    /// Zero-based scale frame for a visible DS banner.
    pub fn ds_frame(&self) -> Option<u8> {
        if self.step == Self::DS_ANIMATION { self.timer.checked_sub(Self::DS_FIRST_DRAW) } else { None }
    }

    pub(crate) fn visible_id(&self) -> Option<BannerId> {
        self.id.filter(|_| self.active && (self.step != Self::DS_ANIMATION || self.timer >= Self::DS_FIRST_DRAW))
    }

    /// Start a banner unless one is showing; `holds`: it stays up until
    /// removed (`Rules::banner_holds`); `steps`: its steps' ticks (the
    /// rules' `effects.banner`). Returns false if one was showing.
    pub fn start(&mut self, id: BannerId, holds: bool, steps: crate::content::BannerSteps) -> bool {
        self.start_as(Some(id), holds, steps)
    }

    /// Start a banner of no banner of its own (`id` none: a telop in a
    /// game whose telop lays the chip's name on the banner block itself,
    /// EXE4's 0x0801650C), in the same steps; false if one was showing.
    pub fn start_as(&mut self, id: Option<BannerId>, holds: bool, steps: crate::content::BannerSteps) -> bool {
        if self.active {
            return false;
        }
        *self = Banner { active: true, step: 0, timer: 0, holds, steps: Some(steps), id, telop: None };
        true
    }

    /// Lay `telop` on the block, in the banners' `steps`, whatever the block
    /// showed (EXE4's 0x0801650C: a telop that is no banner).
    pub fn lay_telop(&mut self, telop: Telop, steps: crate::content::BannerSteps) {
        *self = Banner { active: true, step: 0, timer: 0, holds: false, steps: Some(steps), id: None, telop: Some(telop) };
    }

    /// A telop shows on the block.
    pub fn shows_telop(&self) -> bool {
        self.active && self.telop.is_some()
    }

    pub fn status(&self) -> BannerStatus {
        if !self.active {
            BannerStatus::Done
        } else if self.step == 4 && self.holds {
            BannerStatus::Holding
        } else {
            BannerStatus::Showing
        }
    }

    /// Let a holding banner go: EXE6's `sub_801E780` holds it three more
    /// ticks, then slides it out; EXE4's 0x0801616C slides it out at once
    /// (`BannerSteps::release`).
    pub fn release(&mut self) {
        let Some(steps) = self.steps.filter(|_| self.holds) else { return };
        match steps.release {
            crate::content::BannerRelease::HoldsThreeMore => self.timer = steps.hold.wrapping_sub(3),
            crate::content::BannerRelease::SlidesOut => {
                self.step = 8;
                self.timer = 0;
            }
        }
    }

    /// One tick of the banner task (EXE6's `sub_801CE28`, EXE4's
    /// 0x08014904): the timer counts (EXE6's stops at 5 while a holding
    /// banner holds), then its step's ticks.
    pub fn tick(&mut self) {
        let Some(s) = self.steps.filter(|_| self.active) else { return };
        let next = self.timer.wrapping_add(1);
        let freezes = s.release == crate::content::BannerRelease::HoldsThreeMore;
        if !(freezes && next == 5 && self.step == 4 && self.holds) {
            self.timer = next;
        }
        match self.step {
            0 if self.timer >= s.slide_in => {
                self.step = 4;
                self.timer = 0;
            }
            // (A holding banner holds: EXE6's frozen timer, EXE4's step
            // that doesn't count it.)
            4 if self.timer >= s.hold && !(self.holds && !freezes) => {
                self.step = 8;
                self.timer = 0;
            }
            8 if self.timer >= s.slide_out => self.step = 0xC,
            0xC => self.active = false,
            _ => {}
        }
    }
}
