//! Deterministic Custom Screen and combat phases shared by local play,
//! input replay and network simulation. Inputs always use fixed player slots.
use super::{
    Command, Duel, Fighter, Outcome, Update,
    folder::{Catalog, Folder, Hand},
    programs::Programs,
};
use crate::{Game, ScratchPad, animation::AnimationBank};
use std::sync::Arc;

pub const GAUGE_MAX: u8 = 128;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Build {
    pub folder: Folder,
    pub navicust: super::navicust::Loadout,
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
    Trance,
    Shuffle,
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
    ready: Option<Vec<u16>>,
    trance: bool,
    redraw: bool,
    target: u8,
    form: super::Trance,
    elements: Option<Arc<[u8]>>,
}

impl Selection {
    pub fn order(&self) -> &[usize] {
        &self.order
    }
    pub fn ready(&self) -> bool {
        self.ready.is_some()
    }
    pub fn trance(&self) -> bool {
        self.trance
    }
    pub fn can_trance(&self) -> bool {
        !self.ready()
            && self.order.is_empty()
            && (self.trance
                || self
                    .hand
                    .slots()
                    .iter()
                    .enumerate()
                    .any(|(i, _)| self.sacrifice(i).is_some()))
    }
    fn sacrifice(&self, index: usize) -> Option<u8> {
        let chip = (*self.hand.slots().get(index)?)?;
        let element = *self.elements.as_ref()?.get(usize::from(chip.id))?;
        self.form.available(element).then_some(element)
    }
    fn selected(&self) -> &[usize] {
        if self.trance && !self.order.is_empty() {
            &self.order[1..]
        } else {
            &self.order
        }
    }
    pub fn can_add(&self) -> bool {
        !self.ready()
            && self.elements.is_none()
            && if self.order.is_empty() {
                self.redraw
            } else {
                self.hand.slots().len() < 10
            }
    }
    pub fn can_shuffle(&self) -> bool {
        !self.ready()
            && self.form.shuffles > 0
            && self
                .hand
                .slots()
                .iter()
                .enumerate()
                .any(|(i, c)| c.is_some() && !self.order.contains(&i))
    }
    pub fn can_pick(&self, index: usize) -> bool {
        if self.ready() {
            return false;
        }
        if self.trance && self.order.is_empty() {
            return self.sacrifice(index).is_some();
        }
        if self.order.len() >= 5 || self.order.contains(&index) {
            return false;
        }
        let mut order = self.selected().to_vec();
        order.push(index);
        self.hand.selection(&order).is_some()
    }
    pub fn preview(&self, programs: &Programs) -> Vec<u16> {
        programs.resolve(&self.hand.selection(self.selected()).unwrap_or_default())
    }
    fn apply(&mut self, input: Control, programs: &Programs, duel: &mut Duel, side: usize) {
        if self.ready() {
            return;
        }
        match input {
            Control::Pick(i) if self.can_pick(usize::from(i)) => self.order.push(usize::from(i)),
            Control::Trance if self.can_trance() => self.trance = !self.trance,
            Control::Undo => {
                if self.order.pop().is_none() {
                    self.trance = false;
                }
            }
            Control::Shuffle if self.can_shuffle() => {
                self.hand.shuffle(&self.order);
                duel.shuffle(side);
                self.form.shuffles -= 1;
            }
            Control::Add if self.can_add() && self.order.is_empty() => {
                self.hand.shuffle(&[]);
                self.redraw = false;
            }
            Control::Add if self.elements.is_none() && self.hand.add(&self.order).is_some() => {
                self.order.clear();
                self.ready = Some(Vec::new());
            }
            Control::Confirm if !self.trance || !self.order.is_empty() => {
                let ids = self.preview(programs);
                if ids.iter().all(|&id| duel.supports(id)) {
                    if self.trance {
                        self.target = self.sacrifice(self.order[0]).unwrap();
                        self.trance = false;
                    }
                    self.hand.remove(&self.order);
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
    game: Game,
    duel: Duel,
    phase: Phase,
    selections: [Selection; 2],
    programs: Arc<Programs>,
    gauge: u8,
    last: Option<Update>,
}

/// Reusable validated setup. Only decoded battle data survives import.
pub struct Rules {
    game: Game,
    elements: Option<Arc<[u8]>>,
    catalog: Catalog,
    base: Duel,
    programs: Arc<Programs>,
    pub navicust: super::navicust::Programs,
    legacy_fingerprint: [u8; 32],
    fingerprint: [u8; 32],
}

impl Rules {
    pub fn read(sp: &ScratchPad<'_>, bank: &AnimationBank) -> Result<Self, &'static str> {
        use sha2::{Digest, Sha256};
        let game = sp.game();
        let dummy = Fighter {
            hp: 1,
            attack_level: 1,
            chips: vec![],
        };
        let fighters = [dummy.clone(), dummy];
        let (catalog, programs, base, elements) = match game {
            Game::Pon => (
                Catalog::read(sp)?,
                Programs::read(sp)?,
                Duel::read(sp, bank, fighters)?,
                None,
            ),
            Game::Lon => {
                let data = crate::lon::BattleData::read(sp)?;
                let elements = (0..228)
                    .map(|i| data.catalog.tip(i).unwrap().element)
                    .collect::<Arc<[_]>>();
                (
                    Catalog::from_lon(&data.catalog),
                    Programs::from_lon(&data.catalog),
                    Duel::lon(&data, bank, fighters)?,
                    Some(elements),
                )
            }
        };
        let programs = Arc::new(programs);
        // Only inputs to the simulation belong in the handshake. Names,
        // sort keys, images and audio may legitimately vary by language.
        let mut hash = Sha256::new();
        if game == Game::Lon {
            hash.update(b"LoN-v1");
        }
        hash.update([super::wire::LEGACY_VERSION]);
        hash.update(sp.entry(20).ok_or("missing PA table")?);
        for info in catalog.entries() {
            if game == Game::Lon {
                hash.update([info.class() as u8]);
            }
            hash.update([info.id, info.memory, info.element, info.codes.len() as u8]);
            hash.update(info.power.to_le_bytes());
            hash.update(&info.codes);
        }
        base.hash_rules(&mut hash);
        let legacy_fingerprint = hash.clone().finalize().into();
        let data = sp.entry(18).ok_or("missing program table")?;
        let navicust =
            super::navicust::Programs::read(game, data).ok_or("invalid program table")?;
        hash.update([super::wire::VERSION]);
        hash.update(data);
        Ok(Self {
            game,
            elements,
            catalog,
            base,
            programs,
            legacy_fingerprint,
            navicust,
            fingerprint: hash.finalize().into(),
        })
    }
    pub fn game(&self) -> Game {
        self.game
    }
    pub fn legacy_fingerprint(&self) -> [u8; 32] {
        self.legacy_fingerprint
    }
    pub fn fingerprint(&self) -> [u8; 32] {
        self.fingerprint
    }
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }
    pub fn supports(&self, id: u16) -> bool {
        self.base.supports(id)
    }
    pub fn valid(&self, build: &Build) -> bool {
        let Some(effects) = self.navicust.effects(build.navicust) else {
            return false;
        };
        if Folder::new(
            self.catalog(),
            *build.folder.slots(),
            build.folder.regular(),
            effects.limits,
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
                .all(|&c| self.catalog.lookup(c).is_some() && self.supports(c.id.into()))
    }
    pub fn start(&self, builds: [Build; 2], seeds: [u64; 2]) -> Result<Session, &'static str> {
        if !builds.iter().all(|b| self.valid(b)) {
            return Err("invalid or unsupported build");
        }
        let mut duel = self.base.clone();
        let effects = builds
            .each_ref()
            .map(|b| self.navicust.effects(b.navicust).unwrap());
        duel.configure(&builds, effects);
        let selections = std::array::from_fn(|i| Selection {
            hand: {
                let mut hand = builds[i].folder.hand(seeds[i]);
                hand.resize(effects[i].hand.into());
                hand.refill();
                hand
            },
            redraw: effects[i].redraw,
            order: Vec::new(),
            ready: None,
            trance: false,
            target: 0,
            form: duel.forms()[i],
            elements: self.elements.clone(),
        });
        Ok(Session {
            game: self.game,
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
    pub fn game(&self) -> Game {
        self.game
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
                for (side, (sel, control)) in self.selections.iter_mut().zip(inputs).enumerate() {
                    sel.apply(control, &self.programs, &mut self.duel, side);
                }
                if self.selections.iter().all(Selection::ready) {
                    for sel in &mut self.selections {
                        sel.redraw = false;
                    }
                    let chips = self
                        .selections
                        .each_mut()
                        .map(|sel| sel.ready.take().unwrap());
                    self.duel
                        .load_chips(chips)
                        .expect("validated custom selections");
                    self.duel.confirm(
                        self.selections
                            .each_mut()
                            .map(|sel| std::mem::take(&mut sel.target)),
                    );
                    self.gauge = 0;
                    self.phase = Phase::Battle;
                }
                None
            }
            Phase::Battle => {
                if self.duel.transitioning() {
                    return None;
                }
                if self.gauge == GAUGE_MAX && inputs.contains(&Control::Custom) {
                    for (sel, form) in self.selections.iter_mut().zip(self.duel.forms()) {
                        sel.form = form;
                        if self.game == Game::Lon {
                            sel.hand.resize(form.hand_size());
                        }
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
