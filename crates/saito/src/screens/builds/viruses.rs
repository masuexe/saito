//! Each family's tiers share 100 BugFrags. The rules own the order, base
//! powers, version defaults and palette mappings used by both views.
use super::editor::{Draft, Tab};
use crate::builds::pictures::IdlePose;
use crate::shell::Shell;
use crate::sound::Cue;
use saito_battle::{Content, rules::Fact};
use saito_content_api::{AssetKind, ChipHandle, Data, SpriteId, Value};
use saito_match::{Side, facts::Stated, ids};
use saito_ui::{EditorTab, VirusesView, VirusTier};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::cell::OnceCell;

const FIELD: &str = "virus_feed";
const LIMIT: u8 = 100;
const STEP: u8 = 5;

struct Family {
    chip: ChipHandle,
    start: usize,
    base: Vec<u8>,
    poses: Vec<IdlePose>,
}

struct Layout {
    families: Vec<Family>,
    defaults: Vec<u8>,
}

fn numbers(data: &Data) -> Option<Vec<u8>> {
    let Data::List(items) = data else { return None };
    items.iter().map(|v| u8::try_from(v.int()?).ok()).collect()
}

impl Layout {
    fn read(content: &Content, version: &str) -> Option<Self> {
        let game = content.game();
        let Data::List(rows) = crate::builds::module_data(content, game, "chips/viruses/families")? else { return None };
        let mut families = Vec::new();
        let mut defaults = Vec::new();
        let sprite = |name: &str| content.assets.handle(AssetKind::Sprite, name).map(SpriteId);
        for row in &rows {
            let key = row.field("chip").str()?;
            let chip = ids::chip(content, game, key)?;
            let body = sprite(row.field("sprite").str().unwrap_or(key))?;
            let blade = row.field("blade").str().and_then(sprite);
            let base = numbers(row.field("base"))?;
            let default = numbers(row.field(version))?;
            if base.len() != default.len() || !valid(&default) {
                return None;
            }
            let preview = u8::try_from(row.field("preview").int().unwrap_or(0)).ok()?;
            let idle = numbers(row.field("idle")).unwrap_or_else(|| vec![preview; base.len()]);
            let palettes = numbers(row.field("palettes")).unwrap_or_else(|| (0..base.len() as u8).collect());
            if idle.len() != base.len() || palettes.len() != base.len() {
                return None;
            }
            let poses = (0..base.len()).map(|i| IdlePose {
                sprite: body,
                min_height: 0,
                blade,
                flip: row.field("faces_right") != &Data::Bool(true),
                ground_shadow: row.field("with_sprite") != &Data::Bool(true),
                anim: idle[i],
                palette: palettes[i],
            }).collect();
            families.push(Family { chip, start: defaults.len(), base, poses });
            defaults.extend(default);
        }
        (!families.is_empty()).then_some(Self { families, defaults })
    }

    fn amounts(&self, content: &Content, side: &Side) -> Vec<u8> {
        if let Some(Stated::List(values)) = side.facts.get(content, FIELD)
            && values.len() == self.defaults.len()
        {
            let amounts: Vec<_> = values.into_iter().filter_map(|v| match v {
                Stated::Number(n) => u8::try_from(n).ok(),
                _ => None,
            }).collect();
            if amounts.len() == self.defaults.len() {
                return amounts;
            }
        }
        self.defaults.clone()
    }

    fn write(&self, content: &Content, side: &mut Side, selected: usize, id: &str, index: usize) -> bool {
        let Some(family) = self.families.get(selected) else { return false };
        let mut amounts = self.amounts(content, side);
        let range = family.start..family.start + family.base.len();
        let feed = &mut amounts[range.clone()];
        match id {
            "feed.reset" => feed.copy_from_slice(&self.defaults[range]),
            "feed.clear" => feed.fill(0),
            "feed.tier.less" | "feed.tier.more" => {
                let Some(n) = feed.get_mut(index) else { return false };
                let next = if id == "feed.tier.less" { n.checked_sub(STEP) } else { n.checked_add(STEP) };
                let Some(next) = next else { return false };
                *n = next;
            }
            _ => return false,
        }
        if !valid(feed) {
            return false;
        }
        // Empty is the version default. All-zero custom rows must survive a save.
        let mut facts = Vec::new();
        if amounts != self.defaults {
            facts.extend(amounts.into_iter().map(|n| Fact::Value(Value::Int(n.into()))));
        }
        if let Err(why) = side.set_fact(content, FIELD, &facts) {
            crate::errors::log("allocating BugFrags", &why);
            return false;
        }
        true
    }
}

fn total(feed: &[u8]) -> i32 {
    feed.iter().map(|&n| i32::from(n)).sum()
}

fn valid(feed: &[u8]) -> bool {
    feed.iter().all(|n| n % STEP == 0) && total(feed) <= i32::from(LIMIT)
}

#[derive(Default)]
pub struct Viruses {
    selected: usize,
    layout: OnceCell<Option<Layout>>,
}

impl Viruses {
    fn layout(&self, draft: &Draft) -> Option<&Layout> {
        self.layout.get_or_init(|| Layout::read(draft.content(), draft.side().version(draft.content())?)).as_ref()
    }
}

impl Tab for Viruses {
    fn id(&self) -> EditorTab { EditorTab::Viruses }
    fn fields(&self, _: &Content) -> Vec<String> { vec![FIELD.into()] }
    fn main(&self) -> &'static str { "feed.family" }
    fn cursor(&self) -> Option<usize> { Some(self.selected) }
    fn restore_cursor(&mut self, _: &Draft, _: &Side, cursor: Option<usize>, _: bool) {
        self.selected = cursor.unwrap_or(0);
    }

    fn show(&mut self, shell: &mut Shell, draft: &mut Draft) {
        let Some(layout) = self.layout(draft) else { return };
        let family = &layout.families[self.selected];
        let amounts = layout.amounts(draft.content(), draft.side());
        let range = family.start..family.start + family.base.len();
        let feed = &amounts[range.clone()];
        let ui = shell.ui();
        let view = ui.global::<VirusesView>();
        let names: Vec<_> = draft.with_words(shell, |w| layout.families.iter().map(|f| w.names.chip(f.chip).into()).collect());
        let tiers: Vec<_> = family.poses.iter().enumerate().map(|(i, &pose)| VirusTier {
            frames: draft.kit.pictures.idle(pose),
            label: if i + 1 == feed.len() { "Ω".into() } else { (i + 1).to_string().into() },
            base: family.base[i].into(),
            feed: feed[i].into(),
        }).collect();
        view.set_families(ModelRc::new(VecModel::from(names)));
        view.set_selected(self.selected as i32);
        view.set_tiers(ModelRc::new(VecModel::from(tiers)));
        view.set_used(total(feed));
        view.set_at_default(feed == &layout.defaults[range]);
        view.set_problem(draft.pane_line(shell, &[FIELD.to_string()], false).into());
    }

    fn activate(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32) {
        let Some(layout) = self.layout(draft) else { return };
        let count = layout.families.len();
        let Ok(index) = usize::try_from(index) else { return };
        match id {
            "feed.family" if index < count => self.selected = index,
            "feed.prev" => self.selected = (self.selected + count - 1) % count,
            "feed.next" => self.selected = (self.selected + 1) % count,
            _ => {
                if !draft.edit(|content, side| layout.write(content, side, self.selected, id, index)) {
                    shell.sound.play(Cue::Refused);
                    return;
                }
            }
        }
        shell.sound.play(Cue::Pick);
        self.show(shell, draft);
        // Keep the cursor on this tier when its last step disables the button.
        let ui = shell.ui();
        let view = ui.global::<VirusesView>();
        if id == "feed.tier.more" && view.get_used() == i32::from(LIMIT) {
            shell.nav.focus("feed.tier.less", index as i32);
        } else if id == "feed.tier.less" && view.get_tiers().row_data(index).is_some_and(|tier| tier.feed == 0) {
            shell.nav.focus("feed.tier.more", index as i32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builds::store::{self, Build};
    use saito_match::build::Builds;
    use saito_match::testing::exe3_content;

    #[test]
    fn transfer_clear_restore_and_reopen_virus_feed() {
        let content = exe3_content();
        let game = content.game();
        let builds = Builds::of(&content, game).unwrap();
        for (version, initial) in [("white", 60), ("blue", 80)] {
            let mut build = Build::new(&content, "Feeding", builds.new_build(&content, version).unwrap());
            let layout = Layout::read(&content, build.side.version(&content).unwrap()).unwrap();
            assert_eq!(layout.families.len(), 9);
            assert_eq!(layout.defaults.len(), 38);
            let original = store::text(&content, game, &build);
            assert!(!original.contains(FIELD));
            let side = &mut build.side;
            assert_eq!(layout.amounts(&content, side)[0], initial);
            assert!(!layout.write(&content, side, 0, "feed.tier.more", 3));
            assert!(!layout.write(&content, side, 0, "feed.tier.less", 3));
            assert!(layout.write(&content, side, 0, "feed.tier.less", 0));
            assert!(layout.write(&content, side, 0, "feed.tier.more", 3));
            assert!(layout.write(&content, side, 8, "feed.clear", 0));
            let stored = store::text(&content, game, &build);
            let mut reopened = store::read(&content, game, &stored).unwrap();
            let values = layout.amounts(&content, &reopened.side);
            assert_eq!(values[0], initial - 5);
            assert_eq!(values[3], 5);
            assert_eq!(values[4..32], layout.defaults[4..32]);
            assert_eq!(values[32..], [0; 6]);
            assert!(layout.write(&content, &mut reopened.side, 0, "feed.reset", 0));
            assert!(layout.write(&content, &mut reopened.side, 8, "feed.reset", 0));
            assert_eq!(store::text(&content, game, &reopened), original);
        }
    }

    #[test]
    #[ignore = "requires a local EXE3 ROM in SAITO_ROMS"]
    fn virus_poses_use_battle_sprites_for_all_tiers() {
        use saito_frontend::game;
        let c = exe3_content();
        let game = c.game();
        let loaded = game::load(game, &game::Options { sound: false, ..Default::default() }).unwrap();
        let games = crate::games::Games::read_of(vec![(game, loaded)]);
        let ready = games.read(game).unwrap();
        let layout = Layout::read(ready.content(), "white").unwrap();
        let pictures = crate::builds::pictures::Pictures::new(ready);
        // Body, or in Swordy's case the blade. A single tick means a still.
        let lengths = [1, 1, 33, 30, 82, 34, 1, 58, 1];
        for (family, ticks) in layout.families.iter().zip(lengths) {
            for &pose in &family.poses {
                let frames = pictures.idle(pose);
                assert_eq!(frames.row_count(), ticks, "{pose:?}");
                let first = frames.row_data(0).unwrap();
                let image = first.to_rgba8().unwrap();
                assert!(frames.iter().all(|frame| frame.size() == first.size()));
                if ticks > 1 {
                    assert!(frames.iter().any(|frame| frame.to_rgba8().unwrap().as_bytes() != image.as_bytes()), "{pose:?}");
                }
                assert!(image.width() >= 8 && image.height() >= 8, "{pose:?}");
                if pose.blade.is_some() {
                    let body = pictures.idle(IdlePose { blade: None, ..pose }).row_data(0).unwrap().to_rgba8().unwrap();
                    assert_ne!(image.as_bytes(), body.as_bytes());
                }
            }
        }
    }
}
