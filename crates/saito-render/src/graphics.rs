//! The engine's assets as the game's graphics hold them (docs/design/rules-in-luau.md
//! §7.4). The engine knows an asset by its handle over the names the
//! content gives; the frontend draws a sprite, banner, mugshot or
//! background by the game's own number for it ([`AssetNumbers`], which
//! the loader made when it checked the game's extracted assets against the
//! content), from the game's graphics ([`Graphics`]). A round may be drawn
//! on another game's background (the content's background pool: docs/app.md
//! §1, "The battle's background"), extracted from that game's ROMs: those are
//! [`OtherBackgrounds`], beside the game's graphics.

use saito_assets::{Background, Bundle, Hud, SpriteSheet};
use saito_battle::content::{AssetNumbers, BackgroundId, BannerId, Content, MugshotId, SpriteId};
use saito_battle::setup::BattleSettings;
use saito_content_api::AssetKind;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

mod dark_chips;
mod dark_sword;
mod navi_chips;

/// What makes one game's backgrounds, by name: the host's extraction of
/// that game's ROMs ([`OtherGame::new`]).
pub type Extract = Box<dyn FnOnce() -> Result<BTreeMap<String, Background>, String> + Send>;

/// One other game's backgrounds, by name: extracted from that game's ROMs
/// the first time they are wanted ([`OtherGame::want`]), on a thread of
/// their own, once; none until then. A host keeps them for its run and
/// shares them between the games it loads, so a game is extracted once.
pub struct OtherGame {
    /// The extraction, until it is started.
    extract: Mutex<Option<Extract>>,
    /// Its backgrounds once extracted, or why they couldn't be.
    got: OnceLock<Result<BTreeMap<String, Background>, String>>,
    /// Told when `got` is set.
    done: (Mutex<()>, Condvar),
}

impl OtherGame {
    /// A game's backgrounds, to be extracted by `extract` when first wanted.
    pub fn new(extract: Extract) -> Arc<OtherGame> {
        Arc::new(OtherGame { extract: Mutex::new(Some(extract)), got: OnceLock::new(), done: Default::default() })
    }

    /// A game's backgrounds, extracted already.
    pub fn extracted(backgrounds: BTreeMap<String, Background>) -> Arc<OtherGame> {
        let other = OtherGame { extract: Mutex::new(None), got: OnceLock::new(), done: Default::default() };
        other.set(Ok(backgrounds));
        Arc::new(other)
    }

    /// Its backgrounds, extracted already (the game's own extraction, which
    /// a host has as it loads the game): taken in place of extracting them,
    /// unless they are being extracted now.
    pub fn provide(&self, backgrounds: BTreeMap<String, Background>) {
        let Ok(mut extract) = saito_threads::lock(&self.extract) else { return };
        if extract.take().is_some() {
            self.set(Ok(backgrounds));
        }
    }

    /// Start extracting its backgrounds, on a thread of their own, unless
    /// they are extracted or being extracted.
    pub fn want(self: &Arc<Self>) {
        let Some(extract) = saito_threads::lock(&self.extract).ok().and_then(|mut e| e.take()) else { return };
        #[cfg(target_os = "wasi")]
        {
            self.set(extract());
            return;
        }
        #[cfg(not(target_os = "wasi"))]
        {
            let other = self.clone();
            if let Err(e) = saito_threads::spawn("other backgrounds", move || other.set(extract())) {
                self.set(Err(format!("can't start a thread to extract them: {e}")));
            }
        }
    }

    fn set(&self, mut got: Result<BTreeMap<String, Background>, String>) {
        // Borrow the backdrop alone. Panel types and their tile indices
        // belong to the game playing the match.
        if let Ok(backgrounds) = &mut got {
            for bg in backgrounds.values_mut() {
                bg.field = None;
            }
        }
        let _ = self.got.set(got);
        let _lock = saito_threads::lock(&self.done.0);
        self.done.1.notify_all();
    }

    /// Whether its backgrounds are extracted, or couldn't be.
    pub fn ready(&self) -> bool {
        self.got.get().is_some()
    }

    /// Wait until [`OtherGame::ready`], having wanted them. Never on a
    /// page's main thread, which may not wait: a host there asks `ready`
    /// between its frames.
    pub fn wait(self: &Arc<Self>) {
        self.want();
        if self.ready() {
            return;
        }
        let Ok(mut lock) = self.done.0.lock() else { return };
        while !self.ready() {
            lock = match self.done.1.wait(lock) {
                Ok(l) => l,
                Err(_) => return,
            };
        }
    }

    /// Why its backgrounds couldn't be extracted, once that is known.
    pub fn failure(&self) -> Option<&str> {
        self.got.get()?.as_ref().err().map(String::as_str)
    }

    /// Background `name`, once extracted.
    pub fn get(&self, name: &str) -> Option<&Background> {
        self.got.get()?.as_ref().ok()?.get(name)
    }
}

/// Other games' backgrounds, by game: what a round drawn on one of the
/// background pool's others draws (`Content::other_background`), each game's
/// extracted from its own ROMs when first wanted ([`OtherGame`]). A host has
/// those of the games whose ROMs it has (saito-frontend's `Game::graphics`);
/// a background of a game it hasn't, or not extracted (yet), isn't here, and
/// a round on it is drawn on the one the game's stages are ([`Graphics::round_background`]).
#[derive(Clone, Default)]
pub struct OtherBackgrounds(BTreeMap<String, Arc<OtherGame>>);

impl OtherBackgrounds {
    /// Game `game`'s backgrounds.
    pub fn insert(&mut self, game: &str, other: Arc<OtherGame>) {
        self.0.insert(game.to_string(), other);
    }

    /// Game `game`'s background `name`, if it is here and extracted.
    pub fn get(&self, game: &str, name: &str) -> Option<&Background> {
        self.0.get(game)?.get(name)
    }

    /// Game `game`'s backgrounds, if it is here.
    pub fn game(&self, game: &str) -> Option<&Arc<OtherGame>> {
        self.0.get(game)
    }
}

/// The other games' backgrounds among `ids`, backgrounds of content `c`: each
/// game once.
fn other_games<'c>(c: &'c Content, ids: impl IntoIterator<Item = BackgroundId>) -> Vec<&'c str> {
    let mut games: Vec<&str> = ids.into_iter().filter(|&id| !c.is_own_background(id)).filter_map(|id| Some(c.background_of(id)?.0)).collect();
    games.sort_unstable();
    games.dedup();
    games
}

/// The backgrounds a set of rounds starting with `first` is drawn on: its
/// first round's and each one's after it (`RoundSetup::later_stages`).
pub fn set_backgrounds(first: &saito_battle::setup::RoundSetup) -> Vec<BackgroundId> {
    std::iter::once(first.settings.background).chain(first.later_stages.iter().map(|s| s.background)).collect()
}

type HdArtCache = Mutex<std::collections::HashMap<String, Option<Arc<crate::pictures::Image>>>>;
type HdElementCache = Mutex<std::collections::HashMap<u8, Option<Arc<crate::pictures::Image>>>>;
type HdCrossCache = Mutex<std::collections::HashMap<(String, usize, usize), Option<Arc<crate::pictures::Image>>>>;

/// Share the small set of expensive, language-independent pictures for the
/// lifetime of one loaded game. Ordinary decoded PNGs stay renderer-local.
#[derive(Default)]
pub struct DerivedChipArt {
    started: AtomicBool,
    pictures: HdArtCache,
}

/// A game's graphics, held: shared, with the other games' backgrounds beside
/// them and the numbers the content's assets have in them. A renderer keeps
/// one, so it borrows from nobody (a host keeps a renderer wherever it keeps
/// its state, and several renderers share the same graphics); what a frame
/// draws from is a [`Graphics`] over them ([`GameGraphics::view`]).
#[derive(Clone)]
pub struct GameGraphics {
    bundle: Arc<Bundle>,
    others: Arc<OtherBackgrounds>,
    numbers: Arc<AssetNumbers>,
    hd_art: Arc<HdArtCache>,
    derived: Arc<DerivedChipArt>,
    hd_elements: Arc<HdElementCache>,
    hd_cross: Arc<HdCrossCache>,
}

impl GameGraphics {
    /// The game's graphics `bundle`: every asset is its.
    pub fn new(bundle: Arc<Bundle>) -> GameGraphics {
        GameGraphics {
            bundle,
            others: Default::default(),
            numbers: Default::default(),
            hd_art: Default::default(),
            derived: Default::default(),
            hd_elements: Default::default(),
            hd_cross: Default::default(),
        }
    }

    /// The drawings (`Bundle::drawings`), each once; the chatbox's
    /// coverages made now (`shapes::coverage`).
    pub fn drawings(&self) -> Arc<Vec<saito_assets::shapes::Drawing>> {
        let mut seen = std::collections::HashSet::new();
        let all: Vec<saito_assets::shapes::Drawing> =
            self.bundle.drawings().into_iter().filter(|d| d.hash != 0 && seen.insert(d.hash)).map(|d| saito_assets::shapes::Drawing { words: Vec::new(), ..d.clone() }).collect();
        for d in self.bundle.hud.shapes.chatbox.iter().flatten().flat_map(|m| m.parts.iter().map(|p| &p.drawing)) {
            crate::shapes::coverage(d);
        }
        Arc::new(all)
    }

    /// These graphics, with other games' backgrounds beside them (the
    /// background pool's: [`OtherBackgrounds`]).
    pub fn with_others(self, others: Arc<OtherBackgrounds>) -> GameGraphics {
        GameGraphics { others, ..self }
    }

    /// These graphics, drawing the content's assets as the game's assets
    /// number them (`saito_content::load::asset_numbers`).
    pub fn with_numbers(self, numbers: Arc<AssetNumbers>) -> GameGraphics {
        GameGraphics { numbers, ..self }
    }

    /// Reuse the same game's derived chip pictures across languages and battles.
    pub fn with_derived_art(self, derived: Arc<DerivedChipArt>) -> Self {
        Self { derived, ..self }
    }

    /// The game's numbers for the content's assets.
    pub fn numbers(&self) -> &Arc<AssetNumbers> {
        &self.numbers
    }

    /// The other games' backgrounds beside these graphics.
    pub fn others(&self) -> &Arc<OtherBackgrounds> {
        &self.others
    }

    /// Start extracting the other games' backgrounds among `ids` (backgrounds
    /// of content `c`), each game on a thread of its own ([`OtherGame::want`]).
    pub fn want_backgrounds(&self, c: &Content, ids: impl IntoIterator<Item = BackgroundId>) {
        for game in other_games(c, ids) {
            self.others.game(game).inspect(|o| o.want());
        }
    }

    /// Whether the other games' backgrounds among `ids` are extracted (or
    /// couldn't be, or their games aren't here): a round drawn on one draws
    /// what it will draw from now on.
    pub fn backgrounds_ready(&self, c: &Content, ids: impl IntoIterator<Item = BackgroundId>) -> bool {
        other_games(c, ids).into_iter().all(|game| self.others.game(game).is_none_or(|o| o.ready()))
    }

    /// Extract the other games' backgrounds among `ids` and wait for them
    /// ([`OtherGame::wait`]: never on a page's main thread).
    pub fn wait_backgrounds(&self, c: &Content, ids: impl IntoIterator<Item = BackgroundId> + Clone) {
        self.want_backgrounds(c, ids.clone());
        for game in other_games(c, ids) {
            self.others.game(game).inspect(|o| o.wait());
        }
    }

    /// Warm once off the UI thread. If a card is requested first, or workers
    /// aren't available, the usual on-demand lookup still draws that card.
    pub(crate) fn prepare_hd_chip_art(&self) {
        if self.bundle.custom.hd_chip_art.is_none() || self.derived.started.swap(true, Ordering::Relaxed) {
            return;
        }
        #[cfg(not(target_os = "wasi"))]
        if self.derived_keys().next().is_some() {
            let graphics = self.clone();
            let _ = saito_threads::spawn("HD chip art", move || graphics.warm_derived_art());
        }
    }

    #[cfg(any(test, not(target_os = "wasi")))]
    fn derived_keys(&self) -> impl Iterator<Item = &str> {
        let index = self.bundle.custom.hd_chip_art.as_ref();
        let gallery = index.into_iter().flat_map(|index| index.gallery_pictures.keys().map(String::as_str));
        let dark = dark_chips::CARDS
            .iter()
            .map(|&(key, _)| key)
            .filter(|key| self.bundle.custom.chip_art(key).is_some());
        let navi = navi_chips::CARDS
            .iter()
            .map(|&(key, _, _)| key)
            .filter(move |key| {
                index.is_none_or(|i| !i.entries.contains_key(*key) && !i.shared_pictures.contains_key(*key))
                    && navi_chips::matches_bundle(&self.bundle, key)
            });
        gallery.chain(dark).chain(navi)
    }

    #[cfg(any(test, not(target_os = "wasi")))]
    fn warm_derived_art(&self) {
        let view = self.view();
        for key in self.derived_keys() {
            view.hd_chip_art(key);
        }
    }

    /// What a frame draws from.
    pub fn view(&self) -> Graphics<'_> {
        Graphics {
            bundle: &self.bundle,
            others: &self.others,
            numbers: &self.numbers,
            version: None,
            exe3_hud_style: crate::render::Exe3HudStyle::Auto,
            hd_art: Some(&self.hd_art),
            derived: Some(&self.derived.pictures),
            hd_elements: Some(&self.hd_elements),
            hd_cross: Some(&self.hd_cross),
        }
    }
}

/// No other game's backgrounds.
static NO_OTHERS: std::sync::LazyLock<OtherBackgrounds> = std::sync::LazyLock::new(OtherBackgrounds::default);

/// No asset's number.
static NO_NUMBERS: std::sync::LazyLock<AssetNumbers> = std::sync::LazyLock::new(AssetNumbers::default);

/// The game's graphics as a frame draws them: the match's game's (a match
/// plays one game, docs/design/content-model-v2.md §4.0), which draw its
/// assets and what belongs to no asset (the HUD's frame, the custom
/// screen's), with the other games' backgrounds beside them.
#[derive(Clone)]
pub struct Graphics<'a> {
    bundle: &'a Bundle,
    /// Other games' backgrounds (the background pool's).
    others: &'a OtherBackgrounds,
    /// The game's numbers for the content's assets.
    numbers: &'a AssetNumbers,
    /// The console's version (`Renderer::console_version`): a chip of
    /// another version's shows that version's ROM's art, which this console
    /// draws otherwise (`ChipArt::version`).
    version: Option<&'static str>,
    exe3_hud_style: crate::render::Exe3HudStyle,
    hd_art: Option<&'a HdArtCache>,
    derived: Option<&'a HdArtCache>,
    hd_elements: Option<&'a HdElementCache>,
    hd_cross: Option<&'a HdCrossCache>,
}

impl<'a> Graphics<'a> {
    /// The graphics `bundle`: every asset is its.
    pub fn of(bundle: &'a Bundle) -> Graphics<'a> {
        Graphics {
            bundle, others: &NO_OTHERS, numbers: &NO_NUMBERS, version: None, exe3_hud_style: crate::render::Exe3HudStyle::Auto,
            hd_art: None, derived: None, hd_elements: None, hd_cross: None,
        }
    }

    /// These graphics, with other games' backgrounds beside them.
    pub fn with_others(self, others: &'a OtherBackgrounds) -> Graphics<'a> {
        Graphics { others, ..self }
    }

    /// These graphics, drawing the content's assets as the game's assets
    /// number them.
    pub fn with_numbers(self, numbers: &'a AssetNumbers) -> Graphics<'a> {
        Graphics { numbers, ..self }
    }

    /// The game's numbers for the content's assets.
    pub fn numbers(&self) -> &'a AssetNumbers {
        self.numbers
    }

    /// The game's graphics: its field, its HUD, its custom screen, its
    /// chips' icons and pictures.
    pub fn bundle(&self) -> &'a Bundle {
        self.bundle
    }

    /// Draw a console of `version` (`Renderer::console_version`; None: the
    /// engine's).
    pub fn set_version(&mut self, version: Option<&'static str>) {
        self.version = version;
    }

    /// The console's version, when the frontend says it (`set_version`).
    pub fn version(&self) -> Option<&'static str> {
        self.version
    }

    /// Set the EXE3 HUD & Custom Screen version policy (`Enhancements::exe3_hud_style`).
    pub fn set_exe3_hud_style(&mut self, style: crate::render::Exe3HudStyle) {
        self.exe3_hud_style = style;
    }

    /// The EXE3 HUD & Custom Screen version policy.
    pub fn exe3_hud_style(&self) -> crate::render::Exe3HudStyle {
        self.exe3_hud_style
    }

    /// The version key (`"white"` / `"blue"` etc.) whose HUD and Custom Screen theme
    /// should be drawn for `side`: explicit console version wins (traces), else in
    /// EXE3 obeys `exe3_hud_style` (`Auto` derives from build Giga chips / Style).
    pub(crate) fn theme_version<'x>(&'x self, b: &'x saito_battle::Battle, side: u8) -> &'x str {
        if let Some(v) = self.version {
            return v;
        }
        if b.content.game() == "exe3" {
            return match self.exe3_hud_style {
                crate::render::Exe3HudStyle::White => "white",
                crate::render::Exe3HudStyle::Black => "blue",
                crate::render::Exe3HudStyle::Auto => exe3_auto_version(b, side),
            };
        }
        crate::custom::console_version(b, self, side)
    }

    /// A chip's icon, under its key in the game's graphics.
    pub fn chip_icon(&self, key: &str) -> Option<&'a saito_assets::Tiles> {
        self.bundle.hud.chip_icon(saito_content_api::keys::local(key))
    }

    /// A chip's picture, under its key in the game's graphics.
    pub fn chip_art(&self, key: &str) -> Option<&'a saito_assets::ChipArt> {
        self.bundle.custom.chip_art(saito_content_api::keys::local(key))
    }

    /// A chip's HD picture, cached under its own key. Prefer the Collection entry
    /// and derive missing artwork only for chips in this game.
    pub fn hd_chip_art(&self, key: &str) -> Option<Arc<crate::pictures::Image>> {
        let index = self.bundle.custom.hd_chip_art.as_ref()?;
        let local = saito_content_api::keys::local(key);
        let source = index.entries.get(local).or_else(|| index.shared_pictures.get(local));
        let dark = if source.is_none() { dark_chips::CARDS.iter().find(|(key, _)| *key == local) } else { None };
        let navi = if source.is_none() && dark.is_none() && navi_chips::matches_bundle(self.bundle, local) {
            Some(local)
        } else {
            None
        };
        let gallery = index.gallery_pictures.get(local);
        let cache = if dark.is_some() || navi.is_some() || gallery.is_some() { self.derived } else { self.hd_art };
        if let Some(cache) = cache
            && let Ok(guard) = saito_threads::lock(cache)
            && let Some(cached) = guard.get(local)
        {
            return cached.clone();
        }
        let decoded = match source {
            Some(&(off, sz)) => crate::pictures::decode_hd_chip_art(&index.archive, off, sz),
            None => match gallery {
                Some(&(off, sz)) => crate::pictures::gallery::render(&index.archive, off, sz, local),
                None => self.chip_art(local).and_then(|_| {
                    dark.and_then(|(_, render)| render(self)).or_else(|| navi.and_then(|key| navi_chips::render(self, key)))
                }),
            },
        }
        .map(Arc::new);
        if let Some(cache) = cache
            && let Ok(mut guard) = saito_threads::lock(cache)
        {
            // The foreground and worker may finish the same picture together.
            return guard.entry(local.to_string()).or_insert(decoded).clone();
        }
        decoded
    }

    /// A chip family's Legacy Collection HD element icon (108×108 RGBA8), decoded on demand from
    /// `vol2.dat` and cached in memory; `None` if unavailable.
    pub fn hd_element_icon(&self, family: u8) -> Option<Arc<crate::pictures::Image>> {
        let index = self.bundle.custom.hd_chip_art.as_ref()?;
        if let Some(cache) = self.hd_elements
            && let Ok(guard) = cache.lock()
            && let Some(cached) = guard.get(&family)
        {
            return cached.clone();
        }
        let decoded = index
            .elements
            .get(&family)
            .and_then(|&(off, sz)| crate::pictures::decode_hd_element_icon(&index.archive, off, sz))
            .map(Arc::new);
        if let Some(cache) = self.hd_elements
            && let Ok(mut guard) = cache.lock()
        {
            guard.insert(family, decoded.clone());
        }
        decoded
    }

    /// An EXE6 Legacy Collection HD Cross-selection bar (`288×64` RGBA8) for `version` (`"gregar"`
    /// or `"falzar"`), Cross `number` (`0..5`), and `state` (`0` = selected/color, `1` = unselected/grey,
    /// `2` = marked/cyan) in the bundle's active language; `None` if unavailable.
    pub fn hd_cross_bar(&self, version: &str, number: usize, state: usize) -> Option<Arc<crate::pictures::Image>> {
        let cross = self.bundle.custom.hd_cross_art.as_ref()?;
        if number >= 5 || state >= 3 {
            return None;
        }
        let cache_key = (version.to_string(), number, state);
        if let Some(cache) = self.hd_cross
            && let Ok(guard) = cache.lock()
            && let Some(cached) = guard.get(&cache_key)
        {
            return cached.clone();
        }
        let sheet = cross
            .sheets
            .get(&(version.to_string(), cross.lang.clone()))
            .or_else(|| cross.sheets.get(&(version.to_string(), saito_assets::BASE_LANGUAGE.to_string())))
            .or_else(|| cross.sheets.iter().find(|((v, _), _)| v == version).map(|(_, s)| s))?;
        let rgba = sheet.bars.get(state * 5 + number)?.clone();
        let img = Some(Arc::new(crate::pictures::Image { width: 288, height: 64, rgba }));
        if let Some(cache) = self.hd_cross
            && let Ok(mut guard) = cache.lock()
        {
            guard.insert(cache_key, img.clone());
        }
        img
    }

    /// Sprite `id`'s sheet.
    pub fn sprite(&self, id: SpriteId) -> Option<&'a SpriteSheet> {
        let s = self.numbers.sprite(id.0)?;
        self.bundle.sprite(s.category, s.index)
    }

    /// Banner `id`'s HUD and its number there.
    pub fn banner(&self, id: BannerId) -> Option<(&'a Hud, u8)> {
        let n = self.numbers.number(AssetKind::Banner, id.0)?;
        Some((&self.bundle.hud, n as u8))
    }

    /// Mugshot `id`'s number in the game's HUD.
    pub fn mugshot(&self, id: MugshotId) -> Option<u8> {
        self.numbers.number(AssetKind::Mugshot, id.0).map(|n| n as u8)
    }

    /// Background `id`: one of the game's own, by the number its asset table
    /// gives it; one of the background pool's others, from its own game's,
    /// by its name there ([`OtherBackgrounds`]). None: its game's graphics
    /// haven't it, or aren't here.
    pub fn background(&self, c: &Content, id: BackgroundId) -> Option<&'a Background> {
        if !c.is_own_background(id) {
            let (game, name) = c.background_of(id)?;
            return self.others.get(game, name);
        }
        let n = self.numbers.number(AssetKind::Background, id.0)?;
        self.bundle.background(n as u8)
    }

    /// A practice override may use the default panels or one of this game's
    /// own styles. Never follow a handle into the shared background pool.
    pub fn panel_style(&self, c: &Content, id: BackgroundId) -> Option<&'a saito_assets::Field> {
        if !c.is_own_background(id) {
            return None;
        }
        Some(self.background(c, id)?.field.as_deref().unwrap_or(&self.bundle.field))
    }

    /// One representative per distinct panel set in the original game's
    /// order. Keep palette variants even when their tiles are identical.
    pub fn panel_styles(&self, c: &Content) -> Vec<BackgroundId> {
        if !self.bundle.backgrounds.iter().flatten().any(|bg| bg.field.is_some()) {
            return Vec::new();
        }
        let mut ids = c.game_pool_backgrounds();
        ids.sort_by_key(|id| self.numbers.number(AssetKind::Background, id.0));
        let mut seen = Vec::new();
        ids.retain(|&id| {
            let Some(f) = self.panel_style(c, id) else { return false };
            if seen.contains(&f) {
                return false;
            }
            seen.push(f);
            true
        });
        ids
    }

    /// The background a round of `settings` is drawn on: its own
    /// (`settings.background`), or, where that is another game's that isn't
    /// here (a player without that game's ROMs: [`OtherBackgrounds`]), the
    /// one the game draws its link battle stages on
    /// ([`Content::stage_background`]).
    pub fn round_background(&self, c: &Content, settings: &BattleSettings) -> BackgroundId {
        let id = settings.background;
        match c.is_own_background(id) || self.background(c, id).is_some() {
            true => id,
            false => c.stage_background().unwrap_or(id),
        }
    }
}

fn setup_enum_name<'a>(b: &'a saito_battle::Battle, side: u8, field: &str) -> Option<&'a str> {
    let defs = &b.content.defs;
    let schema = defs.schema(defs.rules()?.setup);
    let block = b.setup.players[side as usize & 1].rules.as_ref()?;
    let fields = schema.fields();
    let index = fields.iter().position(|f| f.name == field)?;
    match (&fields[index].ty, block.get(schema, index)) {
        (saito_content_api::FieldType::Enum(names), saito_content_api::FieldValue::Enum(i)) => {
            names.get(i as usize).map(String::as_str)
        }
        _ => None,
    }
}

/// Automatically derive EXE3 White (`"white"`) vs Black (`"blue"`) from a side's build:
/// Black-exclusive Giga chips (`version = "blue"`) or Shadow Style select `"blue"`,
/// White-exclusive Giga chips / Ground Style / neutral builds default to `"white"`.
pub(crate) fn exe3_auto_version(b: &saito_battle::Battle, side: u8) -> &'static str {
    let mut saw_white = false;
    let defs = &b.content.defs;
    for chip in b.setup.players[side as usize & 1].folder.chips.iter().flatten() {
        let key = &defs.chip(chip.id).key;
        if let Some(saito_content_api::Data::Str(v)) = defs.extension(saito_content_api::Registry::Chip, key, "version") {
            match v.as_str() {
                "blue" => return "blue",
                "white" => saw_white = true,
                _ => {}
            }
        }
    }
    if saw_white {
        return "white";
    }
    match setup_enum_name(b, side, "style_type") {
        Some("shadow") => "blue",
        Some("ground") => "white",
        _ => "white",
    }
}

/// The name content gives `kind` asset `h` (`bomb`), for a problem's
/// text; a background of the pool's others, its game and its name
/// (`exe4:acdc-area`).
pub fn name(c: &Content, kind: AssetKind, h: u16) -> Option<&str> {
    match kind {
        AssetKind::Background if !c.is_own_background(BackgroundId(h)) => c.other_background(BackgroundId(h)),
        _ => c.assets.name(kind, h),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_assets::{ChipIcon, Tiles};
    use saito_battle::content::testing;
    use saito_content_api::keys;

    /// The test content, defined.
    fn content() -> Content {
        let mut c = testing::build();
        c.define().unwrap_or_else(|e| panic!("{e}"));
        c
    }

    /// A game's graphics, told apart by their navi sheet's tile count, with
    /// an icon for the chip `chip` (its key there).
    fn bundle(tiles: usize, chip: &str) -> Bundle {
        let sheet = SpriteSheet {
            category: testing::NAVI_SPRITE.category,
            index: testing::NAVI_SPRITE.index,
            tilesets: vec![Tiles { pixels: vec![1; tiles * Tiles::TILE] }],
            ..SpriteSheet::default()
        };
        let mut b = Bundle { sprites: vec![sheet], ..Bundle::default() };
        b.hud.chip_icons.push(ChipIcon { key: chip.into(), tiles: Tiles { pixels: vec![tiles as u8; 4 * Tiles::TILE] } });
        b
    }

    #[test]
    fn dark_sword_uses_its_own_cache_entry_only_with_hd_art() {
        use crate::pictures::Image;
        use crate::{Enhancements, Renderer};

        let mut bundle = Bundle::default();
        bundle.custom.hd_chip_art = Some(Default::default());
        let mut art = saito_assets::ChipArt { key: "drksword".into(), ..Default::default() };
        art.picture.tiles.pixels = vec![1; 42 * Tiles::TILE];
        bundle.custom.chip_art.push(art);
        let graphics = GameGraphics::new(Arc::new(bundle));
        assert!(graphics.view().hd_chip_art("drksword").is_none(), "no HD Sword source");

        let graphics = GameGraphics::new(graphics.bundle.clone());
        let mut rgba = [255, 150, 60, 255].repeat(512 * 432);
        let blade = (245 * 512 + 200) * 4;
        rgba[blade..blade + 4].copy_from_slice(&[122, 251, 207, 255]);
        let sword = Arc::new(Image { width: 512, height: 432, rgba });
        graphics.hd_art.lock().unwrap().insert("sword".into(), Some(sword.clone()));
        let mut renderer = Renderer::with_graphics(graphics.clone());
        renderer.set_enhancements(Enhancements::NONE, None);
        assert!(!graphics.derived.started.load(Ordering::Relaxed));
        renderer.set_enhancements(Enhancements { hd_chip_art: true, ..Enhancements::NONE }, None);
        assert!(graphics.derived.started.load(Ordering::Relaxed));
        let dark = graphics.view().hd_chip_art("exe5:drksword").unwrap();
        let next = GameGraphics::new(graphics.bundle.clone()).with_derived_art(graphics.derived.clone());
        assert!(Arc::ptr_eq(&next.view().hd_chip_art("drksword").unwrap(), &dark));
        assert_eq!(&dark.rgba[blade..blade + 4], &[255, 175, 221, 255]);
        assert!(Arc::ptr_eq(&sword, &graphics.view().hd_chip_art("sword").unwrap()));
        assert!(graphics.view().hd_chip_art("unknown").is_none());
    }

    #[test]
    fn versioned_gallery_keys_render_and_warm_without_matching_chip_art_entry() {
        let archive = std::env::temp_dir().join(format!("saito-beastout-gallery-test-{}.dat", std::process::id()));
        let page = vec![180u8; 1920 * 1080 * 3];
        let mut png_bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut png_bytes, 1920, 1080);
        encoder.set_color(png::ColorType::Rgb);
        encoder.write_header().unwrap().write_image_data(&page).unwrap();
        std::fs::write(&archive, &png_bytes).unwrap();

        let mut bundle = Bundle::default();
        let mut hd = saito_assets::HdChipArtIndex { archive: archive.clone(), ..Default::default() };
        hd.gallery_pictures.insert("beastout-gregar".into(), (0, png_bytes.len() as u32));
        hd.gallery_pictures.insert("beastout-falzar".into(), (0, png_bytes.len() as u32));
        bundle.custom.hd_chip_art = Some(hd);
        let graphics = GameGraphics::new(Arc::new(bundle));
        let keys: Vec<&str> = graphics.derived_keys().collect();
        assert!(keys.contains(&"beastout-gregar") && keys.contains(&"beastout-falzar"));
        let gregar = graphics.view().hd_chip_art("beastout-gregar").expect("renders Gregar Beast Out");
        let falzar = graphics.view().hd_chip_art("beastout-falzar").expect("renders Falzar Beast Out");
        let _ = std::fs::remove_file(&archive);
        assert_eq!((gregar.width, gregar.height), (512, 432));
        assert_eq!((falzar.width, falzar.height), (512, 432));
        assert_eq!(&gregar.rgba[..4], &[180, 180, 180, 255]);
    }

    /// docs/design/rules-in-luau.md §7.4: an asset draws from the game's
    /// graphics by its number there, and a chip's icon is the game's under
    /// its key there.
    #[test]
    fn each_asset_draws_from_the_games_graphics() {
        let c = content();
        let chip = c.defs.chip(c.defs.chip_by_key("gundels3").expect("a test chip")).key.clone();
        let a = bundle(1, keys::local(&chip));
        let assets = testing::asset_numbers(&c);
        let graphics = Graphics::of(&a).with_numbers(&assets);
        let tiles = |s: Option<&SpriteSheet>| s.expect("a sheet").tilesets[0].pixels.len() / Tiles::TILE;
        assert_eq!(tiles(graphics.sprite(testing::sprite_named(&c, "test-navi"))), 1);
        assert!(std::ptr::eq(graphics.bundle(), &a));
        // A chip's icon by its key there (its local key).
        assert_eq!(graphics.chip_icon(&chip).map(|t| t.pixels[0]), Some(1));
    }

    /// A round drawn on another game's background (the background pool's) draws it from that game's
    /// backgrounds beside the game's graphics; a round whose other background isn't here is drawn on the
    /// one the game's stages are; the game's own backgrounds draw from its graphics as ever.
    #[test]
    fn another_games_background_draws_from_its_own_game() {
        let mut c = content();
        let stage = c.stage_by_key(testing::LINK_BATTLE);
        let own = c.stage_background().expect("the test content's stage background");
        let assets = testing::asset_numbers(&c);
        let number = assets.number(AssetKind::Background, own.0).expect("the stage's background's number") as usize;
        c.background_pool = saito_battle::content::BackgroundPool::new([("zzz".to_string(), "far-area".to_string()), ("zzz".to_string(), "gone".to_string())]);
        let far = c.background_handle("zzz", "far-area").unwrap();
        let gone = c.background_handle("zzz", "gone").unwrap();
        let picture = |first_tile: u16| Background { first_tile, field: Some(Box::default()), ..Background::default() };
        let mut a = bundle(1, "none");
        a.backgrounds = vec![None; number + 1];
        a.backgrounds[number] = Some(picture(7));
        let mut others = OtherBackgrounds::default();
        others.insert("zzz", OtherGame::extracted([("far-area".to_string(), picture(9))].into()));
        let graphics = Graphics::of(&a).with_others(&others).with_numbers(&assets);
        assert_eq!(graphics.background(&c, own).map(|b| b.first_tile), Some(7), "the game's own");
        assert_eq!(graphics.background(&c, far).map(|b| b.first_tile), Some(9), "another game's, from its own");
        assert!(graphics.background(&c, own).unwrap().field.is_some());
        assert!(graphics.background(&c, far).unwrap().field.is_none());
        assert!(graphics.panel_style(&c, own).is_some());
        assert!(graphics.panel_style(&c, far).is_none());
        assert_eq!(graphics.background(&c, gone), None, "its game hasn't it");
        let settings = |background| BattleSettings { stage, background, effects: 0 };
        assert_eq!(graphics.round_background(&c, &settings(far)), far);
        assert_eq!(graphics.round_background(&c, &settings(gone)), own, "the stage's own");
        assert_eq!(graphics.round_background(&c, &settings(own)), own);
        assert_eq!(name(&c, AssetKind::Background, far.0), Some("zzz:far-area"));
        assert_eq!(Graphics::of(&a).round_background(&c, &settings(far)), own, "no other game's here");
    }

    /// Another game's backgrounds are extracted the first time they are wanted, on a thread of their own, and
    /// once: wanted again, or by other graphics that share them, nothing is extracted again. Until then none is
    /// drawn (a round on one, the game's stages'); a game's own given in their place is never extracted; a failure is
    /// ready too, and says why.
    #[test]
    fn another_games_backgrounds_are_extracted_once_when_wanted() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let mut c = content();
        let stage = c.stage_by_key(testing::LINK_BATTLE);
        let own = c.stage_background().expect("the test content's stage background");
        c.background_pool = saito_battle::content::BackgroundPool::new([("zzz".to_string(), "far-area".to_string())]);
        let far = c.background_handle("zzz", "far-area").unwrap();
        let made = Arc::new(AtomicUsize::new(0));
        let counted = made.clone();
        let other = OtherGame::new(Box::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(20));
            Ok([("far-area".to_string(), Background { first_tile: 9, ..Background::default() })].into())
        }));
        let mut others = OtherBackgrounds::default();
        others.insert("zzz", other.clone());
        let held = GameGraphics::new(Arc::new(bundle(1, "none"))).with_others(Arc::new(others)).with_numbers(Arc::new(testing::asset_numbers(&c)));
        let shared = held.clone();
        let settings = BattleSettings { stage, background: far, effects: 0 };
        assert!(!held.backgrounds_ready(&c, [far]) && held.backgrounds_ready(&c, [own]), "not wanted yet; the game's own needs none");
        assert_eq!(held.view().round_background(&c, &settings), own, "not extracted: the stage's own");
        held.want_backgrounds(&c, [far]);
        shared.wait_backgrounds(&c, [far, own]);
        assert!(held.backgrounds_ready(&c, [far]));
        assert_eq!(held.view().background(&c, far).map(|b| b.first_tile), Some(9));
        assert_eq!(held.view().round_background(&c, &settings), far);
        held.wait_backgrounds(&c, [far]);
        assert_eq!(made.load(Ordering::SeqCst), 1, "extracted once");
        let given = OtherGame::new(Box::new(|| panic!("a game's own backgrounds given aren't extracted")));
        given.provide(BTreeMap::new());
        given.wait();
        assert!(given.ready() && given.failure().is_none());
        let failed = OtherGame::new(Box::new(|| Err("no ROMs".to_string())));
        failed.wait();
        assert_eq!(failed.failure(), Some("no ROMs"));
    }
}
