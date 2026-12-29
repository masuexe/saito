//! Deterministic Custom Screen and combat phases shared by local play,
//! input replay and network simulation. Inputs always use fixed player slots.
use super::{
    Command, Duel, Fighter, Outcome, Update,
    folder::{Catalog, Folder, Hand},
    programs::Programs,
};
use crate::{ScratchPad, animation::AnimationBank};
use std::sync::Arc;

pub const GAUGE_MAX: u8 = 128;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Build {
    pub folder: Folder,
    pub hp: u16,
    pub attack_level: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Control {
    #[default]
    Wait,
    Pick(u8),
    Undo,
    Add,
    Confirm,
    Play(Command),
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Custom,
    Battle,
    Finished(Outcome),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub hand: Hand,
    order: Vec<usize>,
    ready: Option<Vec<u8>>,
}

impl Selection {
    pub fn order(&self) -> &[usize] {
        &self.order
    }
    pub fn ready(&self) -> bool {
        self.ready.is_some()
    }
    pub fn can_pick(&self, index: usize) -> bool {
        if self.ready() {
            return false;
        }
        let mut order = self.order.clone();
        order.push(index);
        self.hand.selection(&order).is_some()
    }
    pub fn preview(&self, programs: &Programs) -> Vec<u8> {
        programs.resolve(&self.hand.selection(&self.order).unwrap_or_default())
    }
    fn apply(&mut self, input: Control, programs: &Programs, duel: &Duel) {
        if self.ready() {
            return;
        }
        match input {
            Control::Pick(i) if self.can_pick(usize::from(i)) => self.order.push(usize::from(i)),
            Control::Undo => {
                self.order.pop();
            }
            Control::Add if self.hand.add(&self.order).is_some() => {
                self.order.clear();
                self.ready = Some(Vec::new());
            }
            Control::Confirm => {
                let ids = self.preview(programs);
                if ids.iter().all(|&id| duel.supports(id)) {
                    self.hand.confirm(&self.order);
                    self.hand.compact();
                    self.order.clear();
                    self.ready = Some(ids);
                }
            }
            _ => {}
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    duel: Duel,
    phase: Phase,
    selections: [Selection; 2],
    programs: Arc<Programs>,
    gauge: u8,
    last: Option<Update>,
}

/// Reusable validated setup. Only decoded battle data survives import.
pub struct Rules {
    catalog: Catalog,
    base: Duel,
    programs: Arc<Programs>,
    fingerprint: [u8; 32],
}

impl Rules {
    pub fn read(sp: &ScratchPad<'_>, bank: &AnimationBank) -> Result<Self, &'static str> {
        use sha2::{Digest, Sha256};
        let catalog = Catalog::read(sp)?;
        let programs = Arc::new(Programs::read(sp)?);
        let dummy = Fighter {
            hp: 1,
            attack_level: 1,
            chips: vec![],
        };
        let base = Duel::read(sp, bank, [dummy.clone(), dummy])?;
        // Only inputs to the simulation belong in the handshake. Names,
        // sort keys, images and audio may legitimately vary by language.
        let mut hash = Sha256::new();
        hash.update([super::wire::VERSION]);
        hash.update(sp.entry(20).ok_or("missing PA table")?);
        for info in catalog.entries() {
            hash.update([info.id, info.memory, info.element, info.codes.len() as u8]);
            hash.update(info.power.to_le_bytes());
            hash.update(&info.codes);
        }
        base.hash_rules(&mut hash);
        Ok(Self {
            catalog,
            base,
            programs,
            fingerprint: hash.finalize().into(),
        })
    }
    pub fn fingerprint(&self) -> [u8; 32] {
        self.fingerprint
    }
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }
    pub fn supports(&self, id: u8) -> bool {
        self.base.supports(id)
    }
    pub fn valid(&self, build: &Build) -> bool {
        if Folder::new(
            self.catalog(),
            *build.folder.slots(),
            build.folder.regular(),
            super::folder::Limits {
                memory: 99,
                ..Default::default()
            },
        )
        .is_err()
        {
            return false;
        }
        (1..=1000).contains(&build.hp)
            && (1..=5).contains(&build.attack_level)
            && build
                .folder
                .slots()
                .iter()
                .all(|&c| self.catalog.lookup(c).is_some() && self.supports(c.id))
    }
    pub fn start(&self, builds: [Build; 2], seeds: [u64; 2]) -> Result<Session, &'static str> {
        if !builds.iter().all(|b| self.valid(b)) {
            return Err("invalid or unsupported PoN build");
        }
        let mut duel = self.base.clone();
        duel.configure(&builds);
        let selections = std::array::from_fn(|i| Selection {
            hand: builds[i].folder.hand(seeds[i]),
            order: Vec::new(),
            ready: None,
        });
        Ok(Session {
            duel,
            phase: Phase::Custom,
            selections,
            programs: self.programs.clone(),
            gauge: 0,
            last: None,
        })
    }
}

impl Session {
    pub fn read(
        sp: &ScratchPad<'_>,
        bank: &AnimationBank,
        builds: [Build; 2],
        seeds: [u64; 2],
    ) -> Result<Self, &'static str> {
        Rules::read(sp, bank)?.start(builds, seeds)
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn gauge(&self) -> u8 {
        self.gauge
    }
    pub fn selections(&self) -> &[Selection; 2] {
        &self.selections
    }
    pub fn duel(&self) -> &Duel {
        &self.duel
    }
    pub fn last(&self) -> Option<Update> {
        self.last
    }
    pub fn programs(&self) -> &Programs {
        &self.programs
    }

    pub fn step(&mut self, inputs: [Control; 2]) -> Option<Update> {
        match self.phase {
            Phase::Finished(_) => None,
            Phase::Custom => {
                for (sel, control) in self.selections.iter_mut().zip(inputs) {
                    sel.apply(control, &self.programs, &self.duel);
                }
                if self.selections.iter().all(Selection::ready) {
                    let chips = self
                        .selections
                        .each_mut()
                        .map(|sel| sel.ready.take().unwrap());
                    self.duel
                        .load_chips(chips)
                        .expect("validated custom selections");
                    self.gauge = 0;
                    self.phase = Phase::Battle;
                }
                None
            }
            Phase::Battle => {
                if self.gauge == GAUGE_MAX && inputs.contains(&Control::Custom) {
                    for sel in &mut self.selections {
                        sel.hand.refill();
                    }
                    self.phase = Phase::Custom;
                    return None;
                }
                let commands = inputs.map(|input| match input {
                    Control::Play(cmd) => cmd,
                    _ => Command::default(),
                });
                let update = self.duel.step(commands)?;
                self.gauge = (self.gauge + 1).min(GAUGE_MAX);
                if let Some(outcome) = update.outcome {
                    self.phase = Phase::Finished(outcome);
                }
                self.last = Some(update);
                Some(update)
            }
        }
    }
}
