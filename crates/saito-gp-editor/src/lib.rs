//! Desktop GP editor shared by Saito and the standalone deck example.
#![cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
mod art;
mod files;
mod inspector;
mod preview;
use exegp_compat::{Catalog, Chip, Deck, Error, L, NAVIS, R};
use files::Draft;
use slint::{CloseRequestResponse, ComponentHandle, ModelRc, VecModel};
use std::{cell::RefCell, collections::BTreeMap, env, fs, path::PathBuf, rc::Rc};

slint::slint! {
    export { Editor, PreviewOp, PreviewData, PreviewFrame, Fighter, Card, FileTask, FileRequest, InspectOp, InspectorData, SlotRow, PairRow, TrialData, TrialRow, PanelData, LogRow } from "editor.slint";
    export { Theme, Look } from "../../saito-ui/ui/theme.slint";
}

// This window has its own Slint globals, even when opened from Saito.
fn gp_look() -> Look {
    let palettes: toml::Table = include_str!("../../saito-ui/ui/pet-hd.toml")
        .parse()
        .expect("valid built-in PET-HD palettes");
    let gp = &palettes["exegp"];
    let colors = &gp["colors"];
    let rgb = |v: &toml::Value| {
        slint::Color::from_argb_encoded(0xff000000 | v.as_integer().expect("PET-HD RGB") as u32)
    };
    let mut look = Look::default();
    macro_rules! colors {
        ($($field:ident),+ $(,)?) => {
            $(look.$field = rgb(&colors[stringify!($field)]);)+
        };
    }
    colors!(
        ground_top,
        ground_bottom,
        panel,
        raised,
        line,
        inset,
        text,
        muted,
        dim,
        cursor,
        action,
        action_ink,
        frame_stroke,
        btn_shadow,
        active_top,
        active_bot,
        active_border,
        active_shadow,
        slot_bg,
        slot_border,
        bar_start,
        bar_end,
    );
    look.ground_glow =
        rgb(&colors["glow"]).with_alpha(colors["glow_strength"].as_float().unwrap() as f32);
    look.pattern_color = rgb(&gp["backdrop"]["color"]);
    look.pattern_strength = gp["backdrop"]["strength"].as_float().unwrap() as f32;
    look
}

fn reason(error: Error) -> String {
    match error {
        Error::Capacity { used, max } => format!("主槽超限  {used} / {max} MB"),
        Error::SlotIn { used, max } => format!("单槽超限  {used} / {max} MB"),
        Error::MissingNavi => "需要有效的领航员".into(),
        Error::Rom => "请检查 SAITO_EXEGP_ROM，需要 8 MiB 日版 A89J 或美版 A89E".into(),
        Error::Save => "未找到有效存档，请检查文件和存档栏位".into(),
        Error::Slot | Error::InvalidChip => "芯片编号或槽位无效".into(),
    }
}

fn card(chip: &Chip, rom: &[u8]) -> Card {
    let text = chip.zh_hans();
    Card {
        id: chip.id.into(),
        icon: art::icon(rom, chip.id).unwrap_or_default(),
        art: art::artwork(rom, chip.id).unwrap_or_default(),
        name: chip.display_name().into(),
        original: chip.name.as_str().into(),
        stats: text
            .map_or("", |t| t.stats.as_str())
            .replace(' ', "    ")
            .into(),
        effect: text.map_or("", |t| t.effect.as_str()).into(),
        action: text
            .and_then(|t| t.action.as_deref())
            .unwrap_or_default()
            .into(),
        hp: chip.hp.into(),
        sp: chip.sp.into(),
        ap: chip.ap.into(),
        mb: chip.mb.into(),
        element: ["无", "火", "水", "木", "电"][usize::from(chip.element)].into(),
        ..Card::default()
    }
}

type Snapshot = (Deck, usize);

#[derive(Default)]
struct History {
    past: Vec<Snapshot>,
    future: Vec<Snapshot>,
}

impl History {
    fn record(&mut self, current: Snapshot) {
        self.past.push(current);
        self.future.clear();
    }

    fn step(&mut self, current: Snapshot, redo: bool) -> Option<Snapshot> {
        let (from, to) = if redo {
            (&mut self.future, &mut self.past)
        } else {
            (&mut self.past, &mut self.future)
        };
        let next = from.pop()?;
        to.push(current);
        Some(next)
    }
}

struct Session {
    rom: Vec<u8>,
    cards: BTreeMap<u8, Card>,
    navis: RefCell<BTreeMap<usize, Option<Rc<art::Navi>>>>,
    floors: [slint::Image; 7],
    effects: art::Effects,
    catalog: Catalog,
    draft: Draft,
    deck: Deck,
    history: History,
    element: Option<u8>,
    only_fitting: bool,
    current: usize,
    query: String,
    sort: usize,
    descending: bool,
    message: String,
}

impl Session {
    fn new(catalog: Catalog, draft: Draft, deck: Deck, rom: &[u8]) -> Self {
        let floors = std::array::from_fn(|i| art::stage_floor(rom, i as u8).unwrap_or_default());
        Self {
            rom: rom.to_vec(),
            effects: art::Effects::read(rom),
            navis: RefCell::new(BTreeMap::new()),
            floors,
            cards: catalog
                .entries()
                .map(|chip| (chip.id, card(chip, rom)))
                .collect(),
            catalog,
            draft,
            deck,
            history: History::default(),
            element: None,
            only_fitting: false,
            current: 1,
            query: String::new(),
            sort: 0,
            descending: false,
            message: String::new(),
        }
    }

    fn navi(&self, id: u8) -> Option<Rc<art::Navi>> {
        let slot = art::Navi::sprite_slot(id)?;
        let mut cache = self.navis.borrow_mut();
        cache
            .entry(slot)
            .or_insert_with(|| art::Navi::read(&self.rom, id).map(Rc::new))
            .clone()
    }

    fn place(&mut self, id: u8) {
        match self.deck.replacing(&self.catalog, self.current, id) {
            Err(e) => self.message = reason(e),
            Ok(next) => {
                self.change(next);
                if id != 0 && self.current > 0 {
                    // Keep the next pick on the same side of the wired / Slot-In boundary.
                    let range = if self.current >= R { R..=L } else { 1..=R - 1 };
                    if let Some(i) = range
                        .clone()
                        .chain(range)
                        .skip_while(|&i| i != self.current)
                        .skip(1)
                        .find(|&i| self.deck.slots()[i] == 0)
                    {
                        self.current = i;
                    }
                }
            }
        }
    }

    fn change(&mut self, next: Deck) {
        if self.deck != next {
            self.history.record((self.deck, self.current));
            self.deck = next;
            self.message.clear();
        }
    }

    fn rearrange(&mut self, target: usize) {
        match self.deck.swapping(&self.catalog, self.current, target) {
            Ok(next) => {
                self.change(next);
                self.current = target;
                self.message.clear();
            }
            Err(e) => self.message = reason(e),
        }
    }

    fn preview(&self, row: &mut Card, result: Result<Deck, Error>, single_slot: bool) {
        match result {
            Ok(next) if single_slot => {
                row.budget = format!("单槽  {} / {} MB", row.mb, next.limit()).into();
            }
            Ok(next) => {
                row.budget = format!(
                    "主槽  {} / {} MB",
                    next.used(&self.catalog),
                    next.capacity(&self.catalog)
                )
                .into();
            }
            Err(e) => row.issue = reason(e).into(),
        }
    }

    fn library(&self) -> Vec<Card> {
        let mut chips: Vec<_> = self
            .catalog
            .entries()
            .filter(|c| NAVIS.contains(&c.id) == (self.current == 0))
            .filter(|c| self.element.is_none_or(|element| c.element == element))
            .filter(|c| c.matches_query(&self.query))
            .collect();
        chips.sort_by(|a, b| {
            let order = match self.sort {
                1 => a.display_name().cmp(b.display_name()),
                2 => a.hp.cmp(&b.hp),
                3 => a.ap.cmp(&b.ap),
                4 => a.mb.cmp(&b.mb),
                5 => a.sp.cmp(&b.sp),
                6 => a.element.cmp(&b.element),
                _ => a.id.cmp(&b.id),
            };
            if self.descending {
                order.reverse()
            } else {
                order
            }
        });
        chips
            .into_iter()
            .map(|chip| {
                let mut row = self.cards[&chip.id].clone();
                let result = self.deck.replacing(&self.catalog, self.current, chip.id);
                self.preview(&mut row, result, self.current >= R);
                row
            })
            .filter(|row| !self.only_fitting || row.issue.is_empty())
            .collect()
    }

    fn render(&self, ui: &Editor) {
        let slots: Vec<_> = self
            .deck
            .slots()
            .iter()
            .enumerate()
            .map(|(slot, &id)| {
                let mut row = self.cards.get(&id).cloned().unwrap_or_default();
                if self.current != 0 && slot != 0 {
                    let result = self.deck.swapping(&self.catalog, self.current, slot);
                    self.preview(&mut row, result, false);
                }
                row
            })
            .collect();
        ui.set_slots(ModelRc::new(VecModel::from(slots)));
        ui.set_current(self.current as i32);
        ui.set_used(self.deck.used(&self.catalog) as i32);
        ui.set_capacity(self.deck.capacity(&self.catalog) as i32);
        ui.set_limit(self.deck.limit().min(i32::MAX as u32) as i32);
        ui.set_sort_key(self.sort as i32);
        ui.set_reverse(self.descending);
        ui.set_library(ModelRc::new(VecModel::from(self.library())));
        ui.set_untitled(self.draft.path.is_none());
        ui.set_file(
            self.draft
                .path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|name| name.to_string_lossy().as_ref().into())
                .unwrap_or_else(|| "未命名构筑".into()),
        );
        ui.set_dirty(self.draft.dirty(self.deck));
        ui.set_can_undo(!self.history.past.is_empty());
        ui.set_can_redo(!self.history.future.is_empty());
        ui.set_status(if self.message.is_empty() {
            format!(
                "{}    /    日版预览规则    ·    领航员容量加成 +{} MB    ·    R 和 L 不计入主槽容量",
                self.catalog.region().code(), self.deck.bonus()
            )
            .into()
        } else {
            self.message.as_str().into()
        });
    }
}

pub fn run_standalone() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let path = PathBuf::from(args.next().unwrap_or_else(|| "deck.gp.toml".into()));
    if path.as_os_str() == "--help" || path.as_os_str() == "-h" {
        println!("SAITO_EXEGP_ROM=/path/to/gp.gba deck [构筑.gp.toml [只读存档.sav [1|2]]]");
        return Ok(());
    }
    let rom = env::var_os("SAITO_EXEGP_ROM").ok_or_else(|| reason(Error::Rom))?;
    let rom = fs::read(rom).map_err(|e| e.to_string())?;
    let catalog = Catalog::read(&rom).map_err(reason)?;
    let path = env::current_dir().map_err(|e| e.to_string())?.join(path);
    let draft = Draft::open(path, &catalog)?;
    let deck = if let Some(sav) = args.next() {
        if draft.saved.is_some() {
            return Err("从存档导入时，请指定新的 .gp.toml 文件名".into());
        }
        let file = match args.next().as_deref().and_then(|s| s.to_str()) {
            None | Some("1") => 0,
            Some("2") => 1,
            _ => return Err("存档栏位应为 1 或 2".into()),
        };
        Deck::import_sram(&catalog, &fs::read(sav).map_err(|e| e.to_string())?, file)
            .map_err(reason)?
    } else {
        draft.saved.unwrap_or_default()
    };
    if args.next().is_some() {
        return Err("用法：deck [文件.gp.toml [存档.sav [1|2]]]".into());
    }
    let ui = build(catalog, draft, deck, rom, |_| {})?;
    ui.run().map_err(|e| e.to_string())
}

/// Validated catalog and original bytes. Reads on a worker, builds images on the UI thread.
pub struct Source {
    catalog: Catalog,
    bytes: Vec<u8>,
}

impl Source {
    pub fn read(bytes: Vec<u8>) -> Result<Self, String> {
        Ok(Self {
            catalog: Catalog::read(&bytes).map_err(reason)?,
            bytes,
        })
    }

    pub fn open(self, closed: impl Fn(bool) + 'static) -> Result<DeckWindow, String> {
        let ui = build(
            self.catalog,
            Draft::untitled(),
            Deck::default(),
            self.bytes,
            closed,
        )?;
        ui.show().map_err(|e| e.to_string())?;
        Ok(DeckWindow(ui))
    }
}

pub struct DeckWindow(Editor);

impl DeckWindow {
    pub fn window(&self) -> &slint::Window {
        self.0.window()
    }

    /// Ask for confirmation without running a nested event loop. The completion
    /// callback tells the host whether to quit or only release this window.
    pub fn request_quit(&self) {
        self.0.invoke_request_close(true);
    }
}

fn build(
    catalog: Catalog,
    draft: Draft,
    deck: Deck,
    rom: Vec<u8>,
    closed: impl Fn(bool) + 'static,
) -> Result<Editor, String> {
    let ui = Editor::new().map_err(|e| e.to_string())?;
    ui.global::<Theme>().set_look(gp_look());
    let session = Rc::new(RefCell::new(Session::new(catalog, draft, deck, &rom)));
    preview::bind(&ui, session.clone(), rom);
    session.borrow().render(&ui);
    inspector::bind(&ui, session.clone());
    macro_rules! bind {
        ($callback:ident, |$s:ident $(,$arg:ident)*| $body:block) => {{
            let state=session.clone();
            let window=ui.as_weak();
            ui.$callback(move |$($arg),*| {
                let mut state=state.borrow_mut();
                let $s=&mut *state;
                $body
                $s.render(&window.unwrap());
            });
        }}
    }
    bind!(on_select, |s, i| {
        s.current = i as usize;
        s.message.clear();
    });
    bind!(on_swap, |s, i| {
        s.rearrange(i as usize);
    });
    bind!(on_place, |s, id| {
        s.place(id as u8);
    });
    bind!(on_filter, |s, text, element, fitting| {
        s.only_fitting = fitting;
        s.element = u8::try_from(element).ok();
        s.query = text.into();
    });
    bind!(on_sort, |s, i| {
        s.descending = if s.sort == i as usize {
            !s.descending
        } else {
            (2..=5).contains(&i)
        };
        s.sort = i as usize;
    });
    bind!(on_history, |s, redo| {
        if let Some(next) = s.history.step((s.deck, s.current), redo) {
            (s.deck, s.current) = next;
            s.message = if redo { "已重做" } else { "已撤销" }.into();
        }
    });
    bind!(on_clear_board, |s| {
        s.change(s.deck.clear_chips());
    });
    bind!(on_save, |s| {
        s.message = match s.draft.save(s.deck) {
            Ok(()) => "构筑已保存".into(),
            Err(e) => format!("保存失败  {e}"),
        };
    });
    let weak = ui.as_weak();
    let state = session.clone();
    ui.on_list_files(move || {
        let state = state.borrow();
        let ui = weak.unwrap();
        let dir = state.draft.directory();
        ui.set_directory(dir.to_string_lossy().as_ref().into());
        ui.set_neighbors(ModelRc::new(VecModel::from(files::neighbors(&dir))));
    });
    let state = session.clone();
    ui.on_browse(move |task| {
        let dir = state.borrow().draft.directory();
        files::browse(&dir, task)
    });
    let weak = ui.as_weak();
    ui.on_manage(move |request| {
        let mut state = session.borrow_mut();
        match state.manage(request) {
            Ok(()) => {
                state.render(&weak.unwrap());
                slint::SharedString::default()
            }
            Err(error) => error.into(),
        }
    });
    let weak = ui.as_weak();
    ui.window().on_close_requested(move || {
        weak.unwrap().invoke_request_close(false);
        CloseRequestResponse::KeepWindowShown
    });
    let weak = ui.as_weak();
    ui.on_finish(move |quit_host| {
        if let Some(ui) = weak.upgrade()
            && ui.hide().is_ok()
        {
            closed(quit_host);
        }
    });
    Ok(ui)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_uses_the_gp_palette() {
        let look = gp_look();
        assert_eq!(look.panel, slint::Color::from_rgb_u8(0x39, 0x0C, 0x16));
        assert_eq!(look.action, slint::Color::from_rgb_u8(0xFF, 0x52, 0x52));
    }

    #[test]
    fn history_restores_selection_and_discards_the_abandoned_branch() {
        let mut history = History::default();
        let first = (Deck::default(), 1);
        let second = (Deck::default(), R);
        assert_eq!(history.step(first, false), None);
        history.record(first);
        assert_eq!(history.step(second, false), Some(first));
        assert_eq!(history.step(first, true), Some(second));
        assert_eq!(history.step(second, false), Some(first));
        history.record(first);
        assert_eq!(history.step((Deck::default(), L), true), None);
    }

    #[test]
    #[ignore = "local A89J and the disposable round-2 research save"]
    fn picker_and_moves_share_the_same_budget() {
        let catalog =
            Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
        let save = fs::read(env::var_os("SAITO_EXEGP_TEST_SAVE").unwrap()).unwrap();
        let deck = Deck::import_sram(&catalog, &save, 0).unwrap();
        let draft = Draft::untitled();
        let mut s = Session::new(catalog, draft, deck, &[]);
        s.query = "172".into();
        s.element = Some(1);
        let rows = s.library();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].issue.contains("340 / 330"));
        s.only_fitting = true;
        assert!(s.library().is_empty());
        s.current = R;
        assert!(s.library()[0].budget.contains("80 / 80"));
        s.element = Some(2);
        assert!(s.library().is_empty());
        s.place(172);
        let before = s.deck;
        s.rearrange(1);
        assert_eq!((s.deck, s.current), (before, R));
        assert_eq!(s.history.past.len(), 1);
        s.rearrange(3);
        assert_eq!((s.deck.used(&s.catalog), s.current), (330, 3));
        assert_eq!(s.history.past.last(), Some(&(before, R)));
    }

    #[test]
    fn save_roundtrip_and_conflicts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.gp.toml");
        let mut draft = Draft::untitled();
        draft.path = Some(path.clone());
        let deck = Deck::default();
        draft.save(deck).unwrap();
        let original = fs::read_to_string(&path).unwrap();
        assert_eq!(toml::from_str::<Deck>(&original).unwrap(), deck);
        draft.save(deck).unwrap();
        let annotated = format!("# keep this note\n{original}");
        fs::write(&path, &annotated).unwrap();
        assert!(draft.save(deck).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), annotated);
        fs::write(&path, "invalid draft").unwrap();
        assert!(draft.save(deck).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "invalid draft");
        fs::remove_file(&path).unwrap();
        assert!(draft.save(deck).is_err());
        assert!(!path.exists());
    }
}
