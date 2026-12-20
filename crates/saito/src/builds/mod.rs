//! A player's builds (docs/app.md §8): each a side of one game they made, named and kept. What any screen
//! needs of them is here, with no screen's code:
//!
//! - the files ([`store`]: a build's name, its side, what is kept aside while its navi takes none of it), and
//!   a game's builds listed and checked for a list ([`shelf`]);
//! - a build from a save ([`import`]);
//! - what a screen shows of one: the overview's model ([`overview`]), the pictures of what it holds
//!   ([`pictures`]), and a typed problem in the player's words ([`words`]); a build has no version
//!   (docs/design/versions.md §3.3: a new build's starting group has its tag, [`Kit::version_tags`]);
//! - a game's kit for all of that ([`Kit`], [`kit`]): its builds data (`saito_match::build::Builds`), its
//!   pictures and its library's order, made once a game;
//! - its edits ([`edit`]: the folder's, a list's), the library's order ([`order`]), and the views of the tabs to
//!   come, kept from the first app's creator: the NaviCust's grid ([`grid`]), a patch card's lines ([`cards`]),
//!   the auto battle data ([`auto`]).
//!
//! What a game says of its builds (its versions as groups in the order every list shows them, a new build from
//! one, the forms a build chooses, a build checked with its problems typed, its overview, a chip's row and its
//! sorts) is saito-match's `build`.

use crate::games::{Names, Ready};
use crate::shell::Shell;
use saito_battle::Content;
use saito_battle::content::strings::Strings;
use saito_content_api::Registry;
use saito_match::build::{Builds, Choice, Group, Preset, TEXT_TABLE};
use saito_match::ruleset::{Item, Rulesets};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

// (What the tabs to come will call isn't called yet.)
#[allow(dead_code)]
pub mod auto;
#[allow(dead_code)]
pub mod cards;
#[allow(dead_code)]
pub mod edit;
pub mod export;
pub mod external;
#[allow(dead_code)]
pub mod grid;
pub mod import;
#[allow(dead_code)]
pub mod order;
pub mod overview;
pub mod party;
pub mod pictures;
pub mod search;
pub mod shelf;
pub mod store;
mod validation;
pub mod words;

/// Opt-in phase timings, without build names or paths.
pub(crate) struct Timing(&'static str, Option<web_time::Instant>);

impl Timing {
    pub(crate) fn start(phase: &'static str) -> Self {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let enabled = ENABLED.get_or_init(|| std::env::var("SAITO_BUILD_STATS").as_deref() == Ok("1"));
        Self(phase, enabled.then(web_time::Instant::now))
    }
}

impl Drop for Timing {
    fn drop(&mut self) {
        if let Some(start) = self.1 {
            eprintln!("[builds] {} {:?}", self.0, start.elapsed());
        }
    }
}

/// What the builds' views need of a game, made once: its builds data, its pictures and its library's order.
pub struct Kit {
    pub game: String,
    pub ready: Rc<Ready>,
    pub builds: Builds,
    pub pictures: pictures::Pictures,
    validation: RefCell<validation::Validation>,
    pub order: order::Order,
    /// The auto battle data's lists (read of the rules once).
    auto_layout: OnceCell<Option<auto::Layout>>,
    /// The game's rulesets (read of its rules once).
    rulesets: OnceCell<Option<Arc<Rulesets>>>,
    /// The compat tables of the game's content (read once): a save's import, a card's number.
    compat: OnceCell<Option<import::Compat>>,
    /// Every other language's strings table for this game (beyond `content().strings`), loaded lazily once for
    /// cross-language library search (`builds/search.rs`).
    other_locales: OnceCell<Vec<Arc<Strings>>>,
}

impl Kit {
    /// EXE4.5 keeps the fixed A in the shared folder format, but never offers a code choice.
    pub fn has_chip_codes(&self) -> bool {
        !saito_match::capabilities::for_game(&self.game).no_chip_codes
    }

    pub fn chip_code_text(&self, code: saito_battle::content::ChipCode) -> slint::SharedString {
        if self.has_chip_codes() { code.letter().to_string().into() } else { Default::default() }
    }

    pub fn content(&self) -> &Arc<Content> {
        self.ready.content()
    }

    /// The auto battle data's lists, as the game's rules lay them out (`auto::Layout`: their `MODULE`); none where
    /// its setup takes no such data.
    pub fn auto_layout(&self) -> Option<&auto::Layout> {
        self.auto_layout.get_or_init(|| auto::Layout::read(self.content(), module_data(self.content(), &self.game, auto::MODULE).as_ref())).as_ref()
    }

    /// The game's ruleset categories, groups and presets (`saito_match::ruleset::Rulesets`); none where it says
    /// nothing of its rulesets (why is in the log).
    pub fn rulesets(&self) -> Option<Arc<Rulesets>> {
        self.rulesets
            .get_or_init(|| match Rulesets::of(self.content(), &self.game) {
                Ok(r) => Some(Arc::new(r)),
                Err(why) => {
                    crate::errors::log(&format!("reading {}'s rulesets", self.game), &why);
                    None
                }
            })
            .clone()
    }

    /// The compat tables of the content the game is loaded from (`<content>/<game>/compat`), which a save's import
    /// and a card's number read; none where the game has none, or they don't read (why is in the log).
    pub fn compat(&self) -> Option<&import::Compat> {
        self.compat
            .get_or_init(|| {
                let read = import::Compat::of_content(&self.game, &self.ready.loaded.game.dir)?;
                read.map_err(|why| crate::errors::log(&format!("reading {}'s compat tables", self.game), &why)).ok()
            })
            .as_ref()
    }

    /// The number patch card `id` is printed with (`import::card_number`), as the game's content's tables say.
    pub fn card_number(&self, id: &str) -> Option<u8> {
        import::card_number(self.compat()?, id)
    }

    /// All extra locale tables of this game (every `<lang>.toml` other than `locale::OWN`, which is already in
    /// `self.content().strings`), loaded lazily once for cross-language library search.
    pub fn extra_locales(&self) -> &[Arc<Strings>] {
        self.other_locales
            .get_or_init(|| {
                let dir = &self.ready.loaded.game.dir;
                let mut tables = Vec::new();
                for lang in saito_content::locale::languages_of(&dir.join(&self.game)) {
                    if lang == saito_content::locale::OWN {
                        continue;
                    }
                    if let Ok(Some(strings)) = saito_content::locale::load_for(dir, std::slice::from_ref(&self.game), &lang) {
                        tables.push(Arc::new(strings));
                    }
                }
                tables
            })
            .as_slice()
    }

    /// A version's (a group's) name, as the game's strings have it in `names`' language (its id where they have
    /// none).
    pub fn version_name(&self, names: &Names, id: &str) -> String {
        let key = self.builds.group(id).map(|g| g.text_key());
        key.and_then(|k| names.text(TEXT_TABLE, &k)).unwrap_or_else(|| id.to_string())
    }

    /// Every version's tag (a group's: its name in capitals, in its own color), in the game's order: what a new
    /// build starts from (Play's NEW BUILD).
    pub fn version_tags(&self, names: &Names) -> Vec<saito_ui::VersionTag> {
        self.builds.groups.iter().map(|group| self.tag_of(names, group)).collect()
    }

    /// The tag of the version item `item` of `registry` is one's own (a Giga chip, a soul, a Cross, a Beast form: a
    /// definition whose `version` names a group; a card's variant), for its mark in the build editor's rows; none
    /// (no text) where it is no version's.
    pub fn version_tag_of(&self, names: &Names, registry: Registry, item: &Item) -> saito_ui::VersionTag {
        let rulesets = self.rulesets();
        let id = rulesets.as_ref().and_then(|r| r.group_of(registry, item)).map(|g| g.id.clone());
        id.and_then(|id| self.builds.group(&id)).map(|g| self.tag_of(names, g)).unwrap_or_default()
    }

    fn tag_of(&self, names: &Names, group: &Group) -> saito_ui::VersionTag {
        let [_, r, g, b] = group.color.to_be_bytes();
        saito_ui::VersionTag { text: self.version_name(names, &group.id).into(), tone: slint::Color::from_rgb_u8(r, g, b) }
    }
}

/// Heading of choice `choice` (e.g. EXE3's Style / Element), if the game's strings name one.
pub fn choice_label(names: &Names, choice: &Choice) -> Option<String> {
    names.text(TEXT_TABLE, choice.label_key())
}

/// Preset `preset` of choice `choice` (EXE5's Light or Dark), by its name in the game's strings in `names`' language
/// (its id where they have none).
pub fn preset_name(names: &Names, navi: &str, choice: &Choice, preset: &Preset) -> String {
    let key = choice.text_key(preset);
    names.text(TEXT_TABLE, &format!("{navi}.{key}")).or_else(|| names.text(TEXT_TABLE, &key)).unwrap_or_else(|| preset.id.clone())
}

thread_local! {
    /// Each game's kit, by the game's id.
    static KITS: RefCell<HashMap<String, Rc<Kit>>> = RefCell::new(HashMap::new());
}

/// The selected game's kit. None while the game loads, or if it says nothing of its builds (why is in the log).
pub fn kit(shell: &Shell) -> Option<Rc<Kit>> {
    let (game, ready) = shell.ready()?;
    kit_of(&game, &ready)
}

/// Game `game`'s kit, the game loaded.
pub fn kit_of(game: &str, ready: &Rc<Ready>) -> Option<Rc<Kit>> {
    // (A kit is of the game as it was loaded: one loaded again, on other content, has a new one.)
    if let Some(kit) = KITS.with(|kits| kits.borrow().get(game).cloned()).filter(|kit| Rc::ptr_eq(&kit.ready, ready)) {
        return Some(kit);
    }
    let builds = match Builds::of(ready.content(), game) {
        Ok(builds) => builds,
        Err(why) => {
            crate::errors::log(&format!("reading {game}'s builds data"), &why);
            return None;
        }
    };
    let kit = Rc::new(Kit {
        game: game.to_string(),
        ready: ready.clone(),
        builds,
        pictures: pictures::Pictures::new(ready.clone()),
        validation: Default::default(),
        order: order::Order::load(&ready.loaded.game.dir, game),
        auto_layout: OnceCell::new(),
        rulesets: OnceCell::new(),
        compat: OnceCell::new(),
        other_locales: OnceCell::new(),
    });
    KITS.with(|kits| kits.borrow_mut().insert(game.to_string(), kit.clone()));
    Some(kit)
}

/// What module `name` of `game`'s rules returned as the content loaded, as data (a function in it left out,
/// nothing called): the boards a grid draws, the lists the auto battle data are laid out in.
#[allow(dead_code)] // (The tabs to come read them.)
pub fn module_data(content: &Content, game: &str, name: &str) -> Option<saito_content_api::Data> {
    saito_battle::behavior::content_module_data(content, &format!("{game}:{name}"))?.ok()
}

/// EXE3 Dark Chips requiring DarkHole or DarkLcns (`content/exe3/rules/init.luau` `DARK_CHIPS`).
const EXE3_DARK_CHIPS: &[&str] = &["darkaura", "bass", "serenade", "bass-137"];

/// Alignment / dark usage restriction of `chip` for the Folder editor (`S-178`).
///
/// - **EXE3**: only the 4 Dark Chips (`darkaura`, `bass`, `serenade`, `bass-137`), since EXE3 has no Light/Dark karma system.
/// - **EXE4**: `megaman = "light" | "dark"` extension field (63 light / 31 dark).
/// - **EXE5**: `megaman = "light" | "dark"` (55 light / 26 dark), plus `ChipFlags::DARK` (12 Dark Chips).
/// - **EXE6** and others: always `ChipAlign::None`.
pub fn chip_align(content: &Content, game: &str, chip: saito_content_api::ChipHandle) -> saito_ui::ChipAlign {
    match game {
        "exe3" => {
            let key = saito_match::ids::local(&content.defs.chip(chip).key);
            if EXE3_DARK_CHIPS.contains(&key) {
                saito_ui::ChipAlign::Exe3Dark
            } else {
                saito_ui::ChipAlign::None
            }
        }
        "exe4" | "exe5" => {
            let key = &content.defs.chip(chip).key;
            if let Some(saito_content_api::Data::Str(wants)) = content.defs.extension(Registry::Chip, key, "megaman") {
                return match wants.as_str() {
                    "light" => saito_ui::ChipAlign::Light,
                    "dark" => saito_ui::ChipAlign::Dark,
                    _ => saito_ui::ChipAlign::None,
                };
            }
            if game == "exe5" && content.chip(chip).flags.has(saito_battle::content::ChipFlags::DARK) {
                return saito_ui::ChipAlign::DarkChip;
            }
            saito_ui::ChipAlign::None
        }
        _ => saito_ui::ChipAlign::None,
    }
}
