//! Deterministic EXE2 battle characterization harness and regression snapshots.
//!
//! Locks down observable frame-by-frame behavior of shared `content/exe2/lib/*`
//! helpers and high-churn chip bundles (`field`, `pa`, `navis`) before and
//! across structural refactors.

use saito_battle::battle::{Battle, fight, mode};
use saito_battle::content::Content;
use saito_battle::field::PanelType;
use saito_battle::input::{PlayerTick, ScreenChoice, keys};
use saito_content_api::ChipHandle;
use std::sync::{Arc, OnceLock};

fn exe2_content() -> Arc<Content> {
    static EXE2: OnceLock<Arc<Content>> = OnceLock::new();
    EXE2.get_or_init(|| Arc::new(saito_match::testing::defined(&["exe2"]).unwrap_or_else(|e| panic!("content/exe2: {e}")))).clone()
}

pub(crate) struct Exe2Harness {
    pub(crate) content: Arc<Content>,
}

/// Deterministic summary of battle state used to guard refactors against drift.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BattleSummary {
    pub(crate) hp: [u16; 2],
    pub(crate) pos: [(u8, u8); 2],
    pub(crate) dimmed: bool,
    pub(crate) owned_panels: [usize; 2],
    pub(crate) cracked_or_broken: usize,
    pub(crate) rng: u32,
}

#[allow(dead_code)]
impl Exe2Harness {
    pub(crate) fn new() -> Self {
        Self { content: exe2_content() }
    }

    pub(crate) fn chip(&self, name: &str) -> ChipHandle {
        self.content
            .defs
            .chip_by_key(&format!("exe2/{name}"))
            .or_else(|| self.content.defs.chip_by_key(name))
            .unwrap_or_else(|| panic!("missing EXE2 chip `{name}`"))
    }

    pub(crate) fn fight(&self) -> Battle {
        let m = saito_match::pick::live(&self.content, "exe2", 0xBEEF, None).expect("build EXE2 live match");
        let mut b = Battle::new(m.round(&self.content, 0xBEEF), self.content.clone());
        let mut last: [Option<ScreenChoice>; 2] = [None; 2];
        for _ in 0..3000 {
            if b.round.mode == mode::FIGHTING && b.fight.state == fight::FIGHTING {
                break;
            }
            let input = [0, 1].map(|side| {
                last[side] = saito_battle::scenario::custom_choice(&b, side, last[side]);
                PlayerTick::buttons(0).with_choice(last[side])
            });
            b.tick(&input, Default::default());
        }
        assert_eq!(b.round.mode, mode::FIGHTING, "EXE2 battle must enter FIGHTING");
        assert_eq!(b.fight.state, fight::FIGHTING, "EXE2 fight state must be FIGHTING");
        for side in 0..2u8 {
            let p = b.player(side).expect("player object");
            let o = b.objects.get_mut(p);
            o.hp = 1000;
            o.max_hp = 1000;
        }
        self.warp(&mut b, 0, 2, 2);
        self.warp(&mut b, 1, 5, 2);
        self.load_hand(&mut b, 0, &[]);
        self.load_hand(&mut b, 1, &[]);
        b
    }

    pub(crate) fn warp(&self, b: &mut Battle, side: u8, x: u8, y: u8) {
        let p = b.player(side).expect("player object");
        let c = b.objects.get(p).collision;
        if let Some(c) = c {
            b.remove_collision(c);
        }
        let (px, py) = saito_battle::kinds::player::panel_coordinates(x, y);
        let o = b.objects.get_mut(p);
        o.panel.x = x;
        o.panel.y = y;
        o.future_panel = o.panel;
        o.pos.x = px;
        o.pos.y = py;
        b.update_collision_panels(p);
        if let Some(c) = c {
            b.present_collision(c);
        }
    }

    pub(crate) fn load_hand(&self, b: &mut Battle, side: usize, chips: &[&str]) {
        let mut ids = [None; 6];
        let mut dmg = [0u16; 6];
        for (i, &name) in chips.iter().enumerate().take(5) {
            let cid = self.chip(name);
            ids[i] = Some(cid);
            dmg[i] = self.content.defs.chip(cid).record.damage;
        }
        b.hands[side].ids = ids;
        b.hands[side].damage = dmg;
        b.hands[side].attack_bonus = [0; 6];
        b.hands[side].charge_bonus = [0; 6];
        b.hands[side].cursor = 0;
    }

    pub(crate) fn step(b: &mut Battle, p0: u16, p1: u16) {
        b.tick(&[PlayerTick::buttons(p0), PlayerTick::buttons(p1)], Default::default());
    }

    pub(crate) fn hp(b: &Battle, side: u8) -> u16 {
        b.objects.get(b.player(side).expect("player")).hp
    }

    pub(crate) fn panel_type(b: &Battle, x: u8, y: u8) -> PanelType {
        b.field.panel(x, y).expect("valid panel").kind
    }

    pub(crate) fn count_kind(&self, b: &Battle, suffix: &str) -> usize {
        b.objects
            .in_order()
            .into_iter()
            .filter(|&r| {
                let key = saito_match::ids::local(&self.content.defs.kind(b.objects.get(r).kind).key);
                key == suffix || key.ends_with(&format!("/{suffix}"))
            })
            .count()
    }

    pub(crate) fn summary(b: &Battle) -> BattleSummary {
        let p0 = b.objects.get(b.player(0).expect("p0"));
        let p1 = b.objects.get(b.player(1).expect("p1"));
        let mut owned = [0usize; 2];
        let mut cracked_or_broken = 0;
        for y in 1..=3u8 {
            for x in 1..=6u8 {
                if let Some(p) = b.field.panel(x, y) {
                    if (p.alliance as usize) < 2 {
                        owned[p.alliance as usize] += 1;
                    }
                    if p.kind == PanelType(0) || p.kind == PanelType(2) {
                        cracked_or_broken += 1;
                    }
                }
            }
        }
        BattleSummary {
            hp: [p0.hp, p1.hp],
            pos: [(p0.panel.x, p0.panel.y), (p1.panel.x, p1.panel.y)],
            dimmed: b.is_dimmed(),
            owned_panels: owned,
            cracked_or_broken,
            rng: b.rng.state,
        }
    }
}

#[test]
fn exe2_characterization_harness_enters_fighting_deterministically() {
    let h = Exe2Harness::new();
    let mut b1 = h.fight();
    let mut b2 = h.fight();
    for _ in 0..10 {
        Exe2Harness::step(&mut b1, keys::RIGHT, 0);
        Exe2Harness::step(&mut b2, keys::RIGHT, 0);
    }
    assert_eq!(Exe2Harness::summary(&b1), Exe2Harness::summary(&b2));
    assert_eq!(Exe2Harness::summary(&b1).hp, [1000, 1000]);
}
