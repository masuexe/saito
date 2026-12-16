//! The game data the custom screen reads, behind one trait: chip records,
//! the Program Advances, the link navis' own chips and the screen's slot
//! layout. A battle's [`Content`] supplies them; tests use hand-made
//! libraries.

use super::folder::FolderChip;
use crate::content::{BannerId, ChipData, ChipRole, Content, CustomScreenLayout, FormTraits, ProgramAdvance};
use saito_content_api::{ChipHandle, FormHandle, NaviHandle};

/// Game data for the custom screen.
pub trait Library {
    /// A chip's record.
    fn chip(&self, id: ChipHandle) -> &ChipData;
    /// The chip an illegal pick counts as (`roles.chips.invalid`).
    fn invalid_chip(&self) -> ChipHandle;
    /// A Program Advance's place among them (the bit a formed one takes in
    /// the round's record), by the chip it makes.
    fn advance_index(&self, result: ChipHandle) -> u8;
    /// The navi whose own chip `id` is (a link navi's chip), if any.
    fn own_chip_of(&self, id: ChipHandle) -> Option<NaviHandle>;
    /// Whether a navi changes form (MegaMan): the screen offers it its
    /// Crosses and Beast Out.
    fn changes_form(&self, navi: NaviHandle) -> bool;
    /// The words a custom screen's result takes on the link, a tick each
    /// (the sending side's game's flow: `FlowRules::result_words`).
    fn result_words(&self) -> u32 {
        super::SEND_TICKS
    }
    /// What the screen asks of a form.
    fn form_traits(&self, form: FormHandle) -> FormTraits;
    /// The Program Advances, in the order they are tried.
    fn program_advances(&self) -> &[ProgramAdvance];
    /// A link navi's own chip, offered once a round (none for MegaMan).
    fn navi_chip(&self, navi: NaviHandle) -> Option<FolderChip>;
    /// Whether the offer of the navi's own chip draws from the console's
    /// RNG (`NaviData::own_chip_draws`).
    fn navi_chip_draws(&self, _navi: NaviHandle) -> bool {
        false
    }
    /// The navi's no-running message: the characters in each of its lines
    /// (a line after the first with none isn't there; none in the first:
    /// the navi has no message, and L opens none).
    fn run_message(&self, navi: NaviHandle) -> [u8; 3];
    /// Which of its characters move the speaker's mouth, by line
    /// (`RunMessage::talking`). Presentation.
    fn run_message_talking(&self, _navi: NaviHandle) -> [u32; 3] {
        [0; 3]
    }
    /// The lines of a form's description (`FormData::description_lines`:
    /// EXE6's Crosses').
    fn form_description_lines(&self, _form: FormHandle) -> u8 {
        3
    }
    /// DS Custom controls (Y opens chip descriptions alongside R).
    fn extra_buttons(&self) -> bool {
        false
    }
    /// The screen's slot grid and neighbor scans.
    fn layout(&self) -> &CustomScreenLayout;
    /// Whether a banner stays up until let go (the Program Advance's).
    fn banner_holds(&self, id: BannerId) -> bool;
    /// A banner's steps (the rules' `effects.banner`).
    fn banner_steps(&self) -> crate::content::BannerSteps;
    /// When a screen fade toward clear ends (the rules' `effects.fade_clear`).
    fn fade_clear(&self) -> crate::content::FadeClear;
    /// The banner of a Program Advance (`made`), or of a selection that
    /// makes none.
    fn program_advance_banner(&self, made: bool) -> BannerId;
}

impl Library for Content {
    fn chip(&self, id: ChipHandle) -> &ChipData {
        Content::chip(self, id)
    }

    // (The game's: a match plays one, docs/design/content-model-v2.md
    // §4.0.)
    fn result_words(&self) -> u32 {
        self.rules().flow.result_words as u32
    }

    fn invalid_chip(&self) -> ChipHandle {
        self.defs.roles().try_chip(ChipRole::Invalid).expect("the game fills no role chips.invalid")
    }

    fn advance_index(&self, result: ChipHandle) -> u8 {
        self.chip_links(result).advance.expect("a Program Advance's result")
    }

    fn own_chip_of(&self, id: ChipHandle) -> Option<NaviHandle> {
        self.chip_links(id).own_chip_of
    }

    fn changes_form(&self, navi: NaviHandle) -> bool {
        self.navi(navi).changes_form()
    }

    fn form_traits(&self, form: FormHandle) -> FormTraits {
        self.form(form).traits
    }

    fn program_advances(&self) -> &[ProgramAdvance] {
        Content::program_advances(self)
    }

    fn navi_chip(&self, navi: NaviHandle) -> Option<FolderChip> {
        let (id, code) = Content::navi_chip(self, navi)?;
        Some(FolderChip { id, code })
    }

    fn navi_chip_draws(&self, navi: NaviHandle) -> bool {
        self.navi(navi).own_chip_draws
    }

    fn run_message(&self, navi: NaviHandle) -> [u8; 3] {
        let lines = &self.navi(navi).run_message.counts;
        std::array::from_fn(|i| lines.get(i).copied().unwrap_or(0))
    }

    fn run_message_talking(&self, navi: NaviHandle) -> [u32; 3] {
        *self.navi(navi).run_message.talking
    }

    fn form_description_lines(&self, form: FormHandle) -> u8 {
        *self.form(form).description_lines
    }

    fn extra_buttons(&self) -> bool {
        self.rules().extra_buttons()
    }

    fn layout(&self) -> &CustomScreenLayout {
        &self.rules().custom_screen
    }

    fn banner_holds(&self, id: BannerId) -> bool {
        self.rules().banner_holds(id)
    }

    fn banner_steps(&self) -> crate::content::BannerSteps {
        self.rules().effects.banner
    }

    fn fade_clear(&self) -> crate::content::FadeClear {
        self.rules().effects.fade_clear
    }

    fn program_advance_banner(&self, made: bool) -> BannerId {
        use crate::content::BannerRole;
        self.defs.roles().banner(if made { BannerRole::ProgramAdvance } else { BannerRole::ProgramAdvanceEmpty })
    }
}

/// Hand-made chip data for tests.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use crate::content::{ChipClass, ChipCode, ChipFamily, ChipFlags, Element, ExtraChipFlags};

    /// A test library's chip: the number its handle is.
    pub type ChipId = u16;

    /// A chip record with only what the custom screen reads.
    pub fn chip(class: ChipClass, codes: &[ChipCode], flags: u8, damage: u16) -> ChipData {
        ChipData {
            description_lines: crate::content::Shown(3),
            codes: codes.to_vec(),
            element: Element::Null,
            rarity: 0,
            family: ChipFamily(0),
            class,
            art_palette: None,
            mb: 0,
            flags: ChipFlags(flags),
            hit_param: 0,
            lockout: 0,
            extra_flags: ExtraChipFlags::default(),
            damage,
            slot_in_limit: 0,
            formula: None,
            traits: Default::default(),
            trap: None,
            modifier: None,
            program_advances: Vec::new(),
        }
    }

    /// A library of made-up chips: `chips` by number (others are plain
    /// standard chips in every code), and these Program Advances, on the
    /// test content's screen layout. A chip's, navi's or form's handle is
    /// a number of the library's own, with EXE6's numbering: the Beast Out
    /// chip 0x13F, the invalid chip 0x185, the Program Advances from 0x140
    /// and the link navis' own chips from 0x190 (navi 1's); navi 0 changes
    /// form; forms 1 to 5 are Gregar's Crosses and 6 to 10 Falzar's (5 and
    /// 10 with ChargeCross's and DustCross's screens), 0xB and 0xC the
    /// Beasts, a Cross's form in Beast Out 0xC past it, 0x17 and 0x18 Beast
    /// Over.
    pub struct TestLibrary {
        pub chips: Vec<(ChipId, ChipData)>,
        pub program_advances: Vec<ProgramAdvance>,
        pub plain: ChipData,
        pub layout: CustomScreenLayout,
    }

    pub const EVERY_CODE: &[ChipCode] = &[
        ChipCode(0), ChipCode(1), ChipCode(2), ChipCode(3), ChipCode(4), ChipCode(5), ChipCode(6), ChipCode(7),
        ChipCode(8), ChipCode(9), ChipCode(10), ChipCode(11), ChipCode(12), ChipCode(13), ChipCode(14),
        ChipCode(15), ChipCode(16), ChipCode(17), ChipCode(18), ChipCode(19), ChipCode(20), ChipCode(21),
        ChipCode(22), ChipCode(23), ChipCode(24), ChipCode(25), ChipCode(26),
    ];

    /// The test library's forms the tests name.
    pub const DUST_CROSS: FormHandle = FormHandle(0x0A);

    /// The test library's navi with no no-running message.
    pub const SILENT_NAVI: NaviHandle = NaviHandle(0x7F);

    /// The chips the screen names by role, as the test library numbers them.
    pub const INVALID: ChipId = 0x185;
    pub const FIRST_ADVANCE: ChipId = 0x140;
    pub const FIRST_OWN_CHIP: ChipId = 0x190;

    impl TestLibrary {
        pub fn new(chips: Vec<(ChipId, ChipData)>, program_advances: Vec<ProgramAdvance>) -> TestLibrary {
            TestLibrary {
                chips,
                program_advances,
                plain: chip(ChipClass::Standard, EVERY_CODE, 0, 10),
                // (The test content's layout: testdata/content/rules/custom_screen.luau.)
                layout: crate::content::testing::rules().custom_screen,
            }
        }
    }

    impl Library for TestLibrary {
        fn chip(&self, id: ChipHandle) -> &ChipData {
            self.chips.iter().find(|(i, _)| *i == id.0).map(|(_, c)| c).unwrap_or(&self.plain)
        }
        fn invalid_chip(&self) -> ChipHandle {
            ChipHandle(INVALID)
        }
        fn advance_index(&self, result: ChipHandle) -> u8 {
            (result.0 - FIRST_ADVANCE) as u8
        }
        fn own_chip_of(&self, id: ChipHandle) -> Option<NaviHandle> {
            id.0.checked_sub(FIRST_OWN_CHIP - 1).filter(|&n| n >= 1).map(NaviHandle)
        }
        fn changes_form(&self, navi: NaviHandle) -> bool {
            navi.0 == 0
        }
        fn form_traits(&self, _form: FormHandle) -> FormTraits {
            FormTraits::default()
        }
        fn program_advances(&self) -> &[ProgramAdvance] {
            &self.program_advances
        }
        fn navi_chip(&self, _navi: NaviHandle) -> Option<FolderChip> {
            None
        }
        fn run_message(&self, navi: NaviHandle) -> [u8; 3] {
            if navi == SILENT_NAVI { [0; 3] } else { [19, 12, 0] }
        }
        /// Form f's description has f % 3 + 1 lines, so a test can tell
        /// whose description a chatbox shows.
        fn form_description_lines(&self, form: FormHandle) -> u8 {
            (form.0 % 3) as u8 + 1
        }
        fn layout(&self) -> &CustomScreenLayout {
            &self.layout
        }
        fn banner_holds(&self, id: BannerId) -> bool {
            matches!(id.0, 0x24 | 0x34)
        }
        fn banner_steps(&self) -> crate::content::BannerSteps {
            crate::content::BannerSteps {
                slide_in: 5,
                hold: 0x30,
                slide_out: 5,
                release: crate::content::BannerRelease::HoldsThreeMore,
                bounces: true,
            }
        }
        fn fade_clear(&self) -> crate::content::FadeClear {
            crate::content::FadeClear::AtTarget
        }
        fn program_advance_banner(&self, made: bool) -> BannerId {
            BannerId(if made { 0x24 } else { 0x34 })
        }
    }
}
