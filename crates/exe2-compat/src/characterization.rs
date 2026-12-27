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
        // Chip snapshots assume a clear firing lane and ordinary, breakable panels.
        let stage = saito_match::link_stage(&self.content, "exe2", "comp").unwrap();
        let m = saito_match::pick::live(&self.content, "exe2", 0xBEEF, Some(stage)).expect("build EXE2 live match");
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
                    if p.kind == PanelType(0) || p.kind == PanelType(1) || p.kind == PanelType(2) {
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

#[test]
fn exe2_lib_helpers_cannon_swords_grab_guard_gauge_and_bombs() {
    let h = Exe2Harness::new();

    // 1. Cannon (`lib/cannon`) hits opponent in same row for 40 damage.
    {
        let mut b = h.fight();
        h.load_hand(&mut b, 0, &["cannon"]);
        for t in 0..60 {
            Exe2Harness::step(&mut b, if t == 2 { keys::A } else { 0 }, 0);
        }
        assert_eq!(Exe2Harness::hp(&b, 1), 960, "Cannon must deal 40 damage");
    }

    // 2. WideSwrd (`lib/swords`) at front column hits adjacent opponent for 80 damage.
    {
        let mut b = h.fight();
        h.warp(&mut b, 0, 3, 2);
        h.warp(&mut b, 1, 4, 2);
        h.load_hand(&mut b, 0, &["wideswrd"]);
        for t in 0..60 {
            Exe2Harness::step(&mut b, if t == 2 { keys::A } else { 0 }, 0);
        }
        assert_eq!(Exe2Harness::hp(&b, 1), 920, "WideSwrd must deal 80 damage");
    }

    // 3. AreaGrab (`lib/grab`) steals opponent's front column (9 -> 12 owned panels).
    {
        let mut b = h.fight();
        h.load_hand(&mut b, 0, &["areagrab"]);
        for t in 0..180 {
            Exe2Harness::step(&mut b, if t == 2 { keys::A } else { 0 }, 0);
        }
        let s = Exe2Harness::summary(&b);
        assert!(!s.dimmed, "AreaGrab must finish dimming");
        assert_eq!(s.owned_panels, [12, 6], "AreaGrab must steal column 4");
    }

    // 4. Guard (`lib/guard`) blocks incoming Cannon and reflects shockwave onto attacker.
    {
        let mut b = h.fight();
        h.warp(&mut b, 0, 3, 2);
        h.warp(&mut b, 1, 4, 2);
        h.load_hand(&mut b, 0, &["guard"]);
        h.load_hand(&mut b, 1, &["cannon"]);
        for t in 0..120 {
            Exe2Harness::step(&mut b, if t == 2 { keys::A } else { 0 }, if t == 6 { keys::A } else { 0 });
        }
        assert_eq!(Exe2Harness::hp(&b, 0), 1000, "Guard must block Cannon");
        assert!(Exe2Harness::hp(&b, 1) < 1000, "Guard reflection wave must damage attacker");
    }

    // 5. FstGauge & SloGauge (`lib/gauge_speed`) complete dimming cleanly.
    for chip in ["fstgauge", "slogauge"] {
        let mut b = h.fight();
        h.load_hand(&mut b, 0, &[chip]);
        for t in 0..180 {
            Exe2Harness::step(&mut b, if t == 2 { keys::A } else { 0 }, 0);
        }
        assert!(!b.is_dimmed(), "{chip} must finish dimming");
    }

    // 6. MiniBomb (`lib/bombs` / `lib/spawners`) & DynaWave (`lib/projectile`).
    {
        let mut b = h.fight();
        h.warp(&mut b, 0, 2, 2);
        h.warp(&mut b, 1, 5, 2);
        h.load_hand(&mut b, 0, &["minibomb"]);
        for t in 0..90 {
            Exe2Harness::step(&mut b, if t == 2 { keys::A } else { 0 }, 0);
        }
        assert_eq!(Exe2Harness::hp(&b, 1), 950, "MiniBomb thrown 3 panels ahead must deal 50 damage");
    }
    {
        let mut b = h.fight();
        h.load_hand(&mut b, 0, &["dynawave"]);
        for t in 0..120 {
            Exe2Harness::step(&mut b, if t == 2 { keys::A } else { 0 }, 0);
        }
        assert_eq!(Exe2Harness::hp(&b, 1), 910, "DynaWave must travel across row and deal 90 damage");
    }
}

#[test]
fn exe2_field_hotspot_chips_characterization() {
    let h = Exe2Harness::new();

    // 1. PanlOut1 breaks the panel directly ahead (3,2).
    {
        let mut b = h.fight();
        h.load_hand(&mut b, 0, &["panlout1"]);
        for t in 0..45 {
            Exe2Harness::step(&mut b, if t == 2 { keys::A } else { 0 }, 0);
        }
        assert_eq!(Exe2Harness::panel_type(&b, 3, 2), PanelType(1), "PanlOut1 must break (3,2) into a broken panel");
    }

    // 2. TimeBom1 spawns timebomb object and detonates via `lib/hitbox` damaging opponent.
    {
        let mut b = h.fight();
        h.load_hand(&mut b, 0, &["timebom1"]);
        let mut saw_bomb = false;
        for t in 0..320 {
            Exe2Harness::step(&mut b, if t == 2 { keys::A } else { 0 }, 0);
            saw_bomb |= h.count_kind(&b, "timebomb") > 0;
        }
        assert!(saw_bomb, "TimeBom1 must spawn timebomb");
        assert!(!b.is_dimmed(), "TimeBom1 dimming must end");
        assert!(Exe2Harness::hp(&b, 1) < 1000, "TimeBom1 detonation must hit opponent");
    }

    // 3. Mine spawns hidden mine-trap on enemy area and finishes dimming cleanly.
    {
        let mut b = h.fight();
        h.load_hand(&mut b, 0, &["mine"]);
        for t in 0..320 {
            Exe2Harness::step(&mut b, if t == 2 { keys::A } else { 0 }, 0);
        }
        assert!(!b.is_dimmed(), "Mine must finish dimming");
        assert_eq!(h.count_kind(&b, "mine-trap"), 1, "Mine must leave one mine-trap on field");
    }

    // 4. FrntSnsr deploys sensor obstacle and fires ray when opponent stands ahead.
    {
        let mut b = h.fight();
        h.load_hand(&mut b, 0, &["frntsnsr"]);
        let mut saw_sensor = false;
        for t in 0..200 {
            Exe2Harness::step(&mut b, if t == 2 { keys::A } else { 0 }, 0);
            saw_sensor |= h.count_kind(&b, "sensor") > 0;
        }
        assert!(saw_sensor, "FrntSnsr must deploy sensor");
        assert!(Exe2Harness::hp(&b, 1) < 1000, "FrntSnsr must trigger on opponent in same row");
    }

    // 5. Remobit1 spawns remote box + drone and strikes/cracks enemy panels.
    {
        let mut b = h.fight();
        h.load_hand(&mut b, 0, &["remobit1"]);
        let mut saw_drone = false;
        let mut saw_box = false;
        for t in 0..240 {
            Exe2Harness::step(&mut b, if t == 2 { keys::A } else { 0 }, 0);
            saw_drone |= h.count_kind(&b, "remobit-drone") > 0;
            saw_box |= h.count_kind(&b, "remobit-box") > 0;
        }
        assert!(saw_box && saw_drone, "Remobit1 must spawn box and drone");
        assert!(Exe2Harness::summary(&b).cracked_or_broken > 0, "Remobit1 drone must strike and crack/break enemy panels");
    }

    // 6. Geyser thrown 3 panels ahead into a hole at (5,2) erupts in a 3x3 area and hits P1 at (4,2).
    {
        let mut b = h.fight();
        if let Some(p) = b.field.panel_mut(5, 2) {
            p.kind = PanelType(1);
            p.display_kind = PanelType(1);
            p.flags &= !0x10;
        }
        h.warp(&mut b, 1, 4, 2);
        h.load_hand(&mut b, 0, &["geyser"]);
        for t in 0..120 {
            Exe2Harness::step(&mut b, if t == 2 { keys::A } else { 0 }, 0);
        }
        assert_eq!(Exe2Harness::hp(&b, 1), 800, "Geyser eruption from hole (5,2) must deal 200 damage to P1 at (4,2)");
    }
}

#[test]
fn exe2_pa_and_navis_part2_hotspots_characterization() {
    let h = Exe2Harness::new();

    // 1. LifeSrd1 (`chips/pa`) slashes 2x3 area ahead for 400 damage.
    {
        let mut b = h.fight();
        h.warp(&mut b, 0, 3, 2);
        h.warp(&mut b, 1, 5, 2);
        h.load_hand(&mut b, 0, &["lifesrd1"]);
        for t in 0..90 {
            Exe2Harness::step(&mut b, if t == 2 { keys::A } else { 0 }, 0);
        }
        assert_eq!(Exe2Harness::hp(&b, 1), 600, "LifeSrd1 must deal 400 damage");
    }

    // 2. 2xHero (`chips/pa`) multi-hit dimmed PA deals damage and exits dimming cleanly.
    {
        let mut b = h.fight();
        h.load_hand(&mut b, 0, &["2xhero"]);
        for t in 0..540 {
            Exe2Harness::step(&mut b, if t == 2 { keys::A } else { 0 }, 0);
        }
        assert!(!b.is_dimmed(), "2xHero must finish dimming");
        assert!(Exe2Harness::hp(&b, 1) < 1000, "2xHero must damage opponent");
    }

    // 3. Part-2 Navi chips (`chips/navis/part2`): ThunMan, MagnetMn, PlanetMn, Bass.
    for navi in ["thunman", "magnetmn", "planetmn", "bass"] {
        let mut b = h.fight();
        h.load_hand(&mut b, 0, &[navi]);
        for t in 0..520 {
            Exe2Harness::step(&mut b, if t == 2 { keys::A } else { 0 }, 0);
        }
        assert!(!b.is_dimmed(), "{navi} must finish dimming cleanly");
        assert!(Exe2Harness::hp(&b, 1) < 1000, "{navi} must damage opponent");
    }
}
