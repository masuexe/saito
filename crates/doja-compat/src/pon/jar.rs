//! Test-only PoN JP bytecode experiment. Inputs are contacts, not controller
//! buttons. The probe does not simulate movement, collision or elapsed time.
mod class;
mod vm;

use super::data::Tables;
use crate::{ScratchPad, animation::AnimationBank, inflate};
use getgud::{Session, SessionParams, World};
use std::{fs::File, io::Read};
use vm::{Program, State};

type Contact = [i32; 3]; // reaction, power, element

fn sample(key: &str, limit: u64) -> Vec<u8> {
    let mut bytes = vec![];
    File::open(std::env::var_os(key).expect(key))
        .expect(key)
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .unwrap();
    assert!(bytes.len() as u64 <= limit, "oversized {key}");
    bytes
}

fn fixture() -> (Program, [Contact; 5]) {
    let jar = sample("SAITO_PON_JAR", 1024 * 1024);
    let bytes = class::rock(&jar).expect("expected original JP PoN Rock.class");
    let sp = sample("SAITO_PON_SP", 512064);
    let pad = ScratchPad::open(&sp).unwrap();
    let program = Program::read(&bytes, &pad).expect("unsupported JP code or tables");
    let bank = AnimationBank::read(&pad).unwrap();
    let attacks = Tables::read(&pad).unwrap();
    let patterns = inflate(pad.entry(25).unwrap(), 227 * 12).unwrap();
    let contacts = std::array::from_fn(|id| {
        let line = attacks.weapon(id as u8, &bank, &patterns).unwrap().line;
        [line.flinch.into(), line.power.into(), line.element.into()]
    });
    (program, contacts)
}

#[test]
#[ignore = "requires SAITO_PON_JAR and SAITO_PON_SP (JP)"]
fn rock_hit_matches_jvm() {
    let (p, [normal, charged, cannon, hi, mega]) = fixture();
    // Recorded by calling the same methods on a JVM with an isolated CpCanvas.
    // Inputs: hp, terrain, invulnerability, freeze, barrier, skills 5 and 8.
    // Outputs: accepted, hp, invulnerability, pause, deletion, game over,
    // pending invulnerability, barrier, motion and first sequence pointer.
    let initial = [100, 1, 0, 0, 0, 0, 0];
    let flinch = [1, 60, 30, 15, 0, 0, 0, 0, 1, 2];
    let deleted = [1, 0, 16, 16, 16, -1, 0, 0, 1, 2];
    for (contact, [hp, panel, inv, stop, barrier, armor, undershirt], expected) in [
        (normal, initial, [1, 99, 0, 0, 0, 0, 0, 0, 0, 0]),
        (charged, initial, [1, 90, 0, 0, 0, 0, 0, 0, 0, 0]),
        (
            [0, normal[1] * 5, 0],
            [100, 7, 0, 0, 0, 0, 0],
            [1, 97, 0, 0, 0, 0, 0, 0, 0, 0],
        ),
        (cannon, initial, flinch),
        (hi, [100, 7, 0, 0, 0, 0, 0], flinch),
        (mega, initial, deleted),
        (
            cannon,
            [100, 1, 1, 0, 0, 0, 0],
            [0, 100, 1, 0, 0, 0, 0, 0, 0, 0],
        ),
        (
            cannon,
            [100, 1, 1, 1, 0, 0, 0],
            [1, 60, 0, 15, 0, 0, 30, 0, 1, 2],
        ),
        (
            cannon,
            [100, 1, 0, 0, 80, 0, 0],
            [1, 100, 0, 0, 0, 0, 0, 40, 0, 0],
        ),
        (
            cannon,
            [100, 1, 0, 0, 0, 1, 0],
            [1, 60, 30, 0, 0, 0, 0, 0, 0, 0],
        ),
        (
            mega,
            [100, 1, 0, 0, 0, 0, 1],
            [1, 1, 30, 15, 0, 0, 0, 0, 1, 2],
        ),
        (cannon, [1, 1, 0, 0, 0, 0, 1], deleted),
    ] {
        let mut s = p.start(hp).unwrap();
        s[p.field("app/Rock.pane_id")] = panel;
        s[p.field("app/Rock.muteki_cnt")] = inv;
        s[p.field("app/CpCanvas.stop_cnt")] = stop;
        s[p.field("app/Rock.bari")] = barrier;
        s.skills[5] = armor;
        s.skills[8] = undershirt;
        let accepted = p.hit(&mut s, contact).unwrap();
        let actual = [
            accepted.into(),
            s[p.field("app/Rock.hp")],
            s[p.field("app/Rock.muteki_cnt")],
            s[p.field("app/Rock.ani_wait_cnt")],
            s[p.field("app/Rock.syoumetu_cnt")],
            s[p.field("app/CpCanvas.over_cnt")],
            s[p.field("app/Rock.tmp_muteki_cnt")],
            s[p.field("app/Rock.bari")],
            s[p.field("app/Rock.joutai")],
            s.point[0],
        ];
        assert_eq!(
            actual, expected,
            "contact {contact:?}, hp {hp}, panel {panel}"
        );
    }

    // Breaking a barrier requires Attack.init, which this probe cannot run.
    let mut s = p.start(100).unwrap();
    s[p.field("app/Rock.bari")] = 5;
    let before = s.clone();
    assert!(p.hit(&mut s, cannon).is_err());
    assert_eq!(s, before);
}

struct Pair<'a> {
    program: &'a Program,
    sides: [State; 2],
}

impl World for Pair<'_> {
    type Input = Option<Contact>;
    type State = [State; 2];
    type Error = &'static str;
    fn save(&mut self) -> Result<Self::State, Self::Error> {
        Ok(self.sides.clone())
    }
    fn load(&mut self, s: &Self::State) -> Result<(), Self::Error> {
        self.sides.clone_from(s);
        Ok(())
    }
    fn step(&mut self, local: &Self::Input, remotes: &[Self::Input]) -> Result<(), Self::Error> {
        let mut next = self.sides.clone();
        for (side, contact) in next.iter_mut().zip([remotes[0], *local]) {
            if let Some(hit) = contact {
                self.program.hit(side, hit)?;
            }
        }
        self.sides = next;
        Ok(())
    }
}

#[test]
#[ignore = "requires SAITO_PON_JAR and SAITO_PON_SP (JP)"]
fn speculative_deletion_rewinds_both_receivers() {
    let (p, [normal, charged, cannon, _, mega]) = fixture();
    let hp = p.field("app/Rock.hp");
    let sides = [p.start(100).unwrap(), p.start(100).unwrap()];
    let world = || Pair {
        program: &p,
        sides: sides.clone(),
    };
    let mut direct = world();
    let mut delayed = Session::new(SessionParams {
        world: world(),
        initial_state: sides.clone(),
        present_delay: 0,
        initial_remotes: vec![None],
    });
    // getgud needs a confirmed input before it predicts. Repeat a level-5
    // charged shot speculatively to cause a deletion that must be undone.
    let opening = Some([0, charged[1] * 5, 0]);
    direct.step(&None, &[opening]).unwrap();
    let start = direct.save().unwrap();
    delayed.add_remote_input(0, opening, 0);
    delayed.advance(None).unwrap();
    delayed.drain().unwrap();
    assert_eq!(delayed.settled_state(), &start);
    let inputs = [
        (None, None),
        (Some(normal), Some(normal)),
        (Some(mega), Some(cannon)),
        (None, Some(mega)), // blocked by the preceding Cannon's invulnerability
        (None, None),       // advance presents the state *before* the current input
    ];
    let mut checkpoints = Vec::new();
    for (i, (local, remote)) in inputs.into_iter().enumerate() {
        direct.step(&local, &[remote]).unwrap();
        checkpoints.push(direct.save().unwrap());
        let predicted = delayed.advance(local).unwrap();
        assert_eq!(predicted.frame.tick, i as u32 + 1);
        assert_eq!(predicted.frame.state[0][hp], if i == 0 { 50 } else { 0 });
        assert!(predicted.confirmed.is_empty());
    }
    assert_eq!(delayed.settled_state(), &start);
    for (i, (_, remote)) in inputs.into_iter().enumerate() {
        delayed.add_remote_input(0, remote, 0);
        let rows = delayed.drain().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].tick, i as u32 + 1);
        if i == 0 {
            assert_eq!(delayed.last_misprediction_depth(), 4);
        }
        assert_eq!(delayed.settled_state(), &checkpoints[i]);
    }
    assert!(delayed.is_drained());
    assert_eq!(delayed.settled_state().each_ref().map(|s| s[hp]), [9, 0]);
}
