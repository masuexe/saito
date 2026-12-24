//! Collision: hurtboxes and hitboxes registered on panels.
//!
//! There is no global collision pass. Each collidable object, during its
//! own update, first *removes* its registration (resolving hits against
//! whatever is registered on its panels right now), acts on the results,
//! then *presents* itself again. Results land in accumulators both sides
//! read on their next update. See docs/engine/field-collision-damage.md §3.

use crate::battle::Battle;
use crate::content::{Content, DamageWord, Region, RegionRole, SparkRole};
use crate::field;
use crate::object::{ObjectRef, PanelPos};
use saito_content_api::{CollisionHandle, RegionHandle, SparkHandle, StatusHandle};

pub const SLOTS: usize = 32;

/// A handle to a collision slot. Like the game's pointers, a handle can
/// outlive the slot's allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CollisionId(pub u8);

/// Status flags (`f1`).
pub mod f1 {
    pub const GUARD: u32 = 0x1;
    pub const INVISIBLE: u32 = 0x2;
    /// Submerged: collides only with collision types that have bit 0x8 or
    /// 0x1000, in both directions (`sub_3007218`). DiveMan's AI sets it
    /// while he dives (`sub_80FDEFC`). The timed form (`timer::SUBMERGED`)
    /// is held while its timer runs and no action is in use (`sub_8010162`);
    /// its only starter, actor #0x5D variant 1 (`sub_80C49E4`), EXE6 never
    /// spawns, EXE4's PopUp does (0x080CD0E2). See
    /// field-collision-damage.md §4.10.1.
    pub const SUBMERGED: u32 = 0x4;
    pub const INVULNERABLE: u32 = 0x8;
    pub const AIRSHOE: u32 = 0x10;
    pub const FLOATSHOE: u32 = 0x20;
    pub const MOVING: u32 = 0x40;
    /// EXE1 Act00_SetIronBody (AREE 0x080574A4). Independent of the armor form.
    pub const IRON_BODY: u32 = 0x80;
    pub const DEAD: u32 = 0x100;
    pub const FLASHING: u32 = 0x200;
    pub const FLINCHING: u32 = 0x400;
    pub const PARALYZED: u32 = 0x800;
    pub const SLIDING: u32 = 0x1000;
    pub const BLIND: u32 = 0x2000;
    pub const IMMOBILIZED: u32 = 0x4000;
    pub const CONFUSED: u32 = 0x8000;
    pub const FROZEN: u32 = 0x1_0000;
    pub const SUPERARMOR: u32 = 0x2_0000;
    pub const UNDERSHIRT: u32 = 0x4_0000;
    pub const MOVE_COMPLETE: u32 = 0x8_0000;
    pub const DRAG: u32 = 0x10_0000;
    pub const ANGER: u32 = 0x20_0000;
    pub const USING_ACTION: u32 = 0x40_0000;
    pub const AFFECTED_BY_ICE: u32 = 0x200_0000;
    /// Untouchable: `sub_3007218` drops every pair in which either side
    /// has it, so no hit reaches it and it hits nothing; poison panels
    /// don't hurt it either (`sub_801A186`). Falzar Beast Over's form flags
    /// set it (`sub_8014674`), which is why nothing can hit that form.
    pub const UNTOUCHABLE: u32 = 0x800_0000;
    pub const BUBBLED: u32 = 0x8000_0000;
    /// Shadow form (EXE3 `coll+0x05` bit `0x20` / EXE4-6 `f1` bit `0x00800000`):
    /// `sub_3007218` drops non-sword / non-0x1000 pairs so projectiles pass
    /// through without touching barriers, hit sparks, or status effects.
    pub const SHADOW: u32 = 0x0080_0000;
    /// EXE3 Vine Bind (`0x30`..=`0x32`, A6BE `0x080B4EF8`, `obj+0x2E` bit `0x0800`):
    /// stunned like paralysis, blinks green `0x03E0`, mashes out at 4f/tick,
    /// and carries the `wood-vines` (`14-17`) overlay.
    pub const VINE_BOUND: u32 = 0x1000_0000;
    /// Hits still reach it while the battle is dimmed (`sub_3007218`; else
    /// only hitters set up while dimmed do): ElemTrap's trap sets it.
    pub const HIT_WHILE_DIMMED: u32 = 0x0100_0000;
    /// The status word read through an object's missing collision data
    /// (a null pointer): BIOS memory, which game code can't read, gives
    /// the opcode the BIOS last fetched (open bus). After a software
    /// interrupt, such as the object spawn's fill (`ZeroFillByWord`'s
    /// CpuSet), that is 0xE3A02004: EXE6's, the rule's default
    /// (`content::MissingCollisionStatus`). An interrupt in between leaves
    /// 0xE55EC002, which EXE5's console reads there.
    pub const NULL_READ: u32 = 0xE3A0_2004;
}

/// The collision type bits of an attack of each side (side 0's, side
/// 1's): docs/engine/field-collision-damage.md §3.3.
pub const ATTACK_OF: [u32; 2] = [0x8000_0000, 0x4000_0000];

/// The panels each side's attacks were presented on during a tick (a bit a
/// panel at `y * 8 + x`, as `Collision::masks` index them), by side: what
/// [`crate::Battle::attacked_panels`] reads. Kept for a reader of the
/// battle (an AI's view of it), as the panels' highlight is: nothing in
/// the simulation reads it, and the digest leaves it out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AttackLog {
    pub panels: [u64; 2],
}

/// Per-registration-window hit results (zeroed on present).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Accumulators {
    /// Slots already paired with since the last present.
    pub pair_tested: u32,
    /// Everything that touched us, unfiltered.
    pub raw_hit_flags: u32,
    /// What hit us (filtered), plus: 0x1 we were guarded, 0x40 counter
    /// hit, 0x20000 we blocked a hit.
    pub hit_flags: u32,
    /// The same by the other collision's flip (EXE5's +0x6C and +0x70: the
    /// hit registration, 0x080169C8 to 0x08016A68, keeps them only so; an
    /// unflipped hitter's, of either side, and a flipped one's), which
    /// EXE5's obstacle push on any hit reads (0x08017AD8); EXE6 keeps them
    /// unread.
    pub hit_flags_by_flip: [u32; 2],
    pub exclamation: u8,
    pub damage_multiplier: u8,
    pub damage_elements: u8,
    pub raw_elements: u8,
    pub elec_damage: u16,
    pub hit_by: u32,
    pub final_damage: u16,
    /// Damage by element (null, heat, aqua, elec, wood, element 5/poison).
    pub element_damage: [u16; 6],
    pub mood_damage: u16,
    pub counter: u16,
    pub drain_hits: u16,
    pub raw_element_damage: [u16; 6],
    pub inflicted_bugs: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CollisionData {
    pub enabled: u8,
    /// The region it covers around its panel (or the whole field's panels
    /// that meet a condition), or none.
    pub region: Option<RegionHandle>,
    pub element: u8,
    /// Directions a guard blocked from.
    pub guard_dirs: u8,
    pub alliance: u8,
    pub flip: u8,
    pub barrier: u8,
    /// Counter strength (bits 0-6); bit 7 = can't counter.
    pub counter_byte: u8,
    /// What a panel type counts while the body stands on it (poison's
    /// drain, `sub_801A186`).
    pub standing_count: u8,
    /// The spark its hits show, or none.
    pub hit_effect: Option<SparkHandle>,
    /// Region anchor.
    pub panel: PanelPos,
    /// Last move direction: 0 none, 1 up, 2 down, 3 back, 4 forward, 5 other.
    pub direction: u8,
    pub counter_timer: u8,
    pub hit_mod_base: u8,
    pub hit_mod_final: u8,
    /// The hit modifiers of the hits it took by the hitter's flip (EXE5's
    /// +0x18 and +0x19, 0x08016AA6: an unflipped hitter's, of either side,
    /// and a flipped one's), which a push that reads by the hitter's flip
    /// takes (`PushSource::ByHitterFlip`, EXE5's); EXE6's keeps them unread.
    pub hit_mod_by_side: [u8; 2],
    /// Sides (bit 0 = side 0, bit 1 = side 1) that pushed this body while
    /// dimmed, preserved alongside `hit_mod_by_side` so BoyBomb pushes away
    /// from the attacker after dimming ends instead of reversing.
    pub push_sides: u8,
    /// The status its hits carry, and the one the hits it took landed.
    pub status_base: Option<StatusHandle>,
    /// Secondary status slot (Generation-1 / EXE3 dual status pair).
    pub status_base2: Option<StatusHandle>,
    pub status_final: Option<StatusHandle>,
    pub status_final2: Option<StatusHandle>,
    /// Bug code (low byte) and argument (high byte).
    pub bugs: u16,
    pub barrier_weak: u8,
    pub barrier_saved_hmf: u8,
    pub barrier_hp: u16,
    pub barrier_threshold: u16,
    pub secondary_weakness: u8,
    pub secondary_element: u8,
    pub barrier_timer: u16,
    /// Status timers: paralyze, confuse, blind, immobilize, flash,
    /// submerged, invulnerable, freeze, bubble.
    pub status_timers: [u16; 9],
    pub self_damage: u16,
    /// What I am (collision type flags).
    pub self_flags: u32,
    /// What I react to.
    pub target_flags: u32,
    pub parent: Option<ObjectRef>,
    pub f1: u32,
    pub f2: u32,
    /// This slot's bit (`0x80000000 >> slot`).
    pub bit: u32,
    /// Status visual objects and other links (0x48..0x67).
    /// EXE5's +0x2C: how long a body stays under the sea's surface (0xFFFF
    /// while it dives on a panel that submerges: 0x08017030).
    pub dive_timer: u16,
    pub links: [Option<ObjectRef>; 5],
    /// EXE3 Vine Bind overlay (`[obj+0x84]`, EffectObj `0x16` `14-17`).
    pub vine_visual: Option<ObjectRef>,
    /// EXE3 Vine Bind periodic damage countdown (`[obj+0x0D]`, A6BE `0x080ADBD8`):
    /// `0` means idle (next tick under `VINE_BOUND` starts from `60`).
    pub vine_damage_timer: u8,
    pub acc: Accumulators,
}

impl std::hash::Hash for CollisionData {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        let CollisionData {
            enabled,
            region,
            element,
            guard_dirs,
            alliance,
            flip,
            barrier,
            counter_byte,
            standing_count,
            hit_effect,
            panel,
            direction,
            counter_timer,
            hit_mod_base,
            hit_mod_final,
            hit_mod_by_side,
            push_sides,
            status_base,
            status_base2,
            status_final,
            status_final2,
            bugs,
            barrier_weak,
            barrier_saved_hmf,
            barrier_hp,
            barrier_threshold,
            secondary_weakness,
            secondary_element,
            barrier_timer,
            status_timers,
            self_damage,
            self_flags,
            target_flags,
            parent,
            f1,
            f2,
            bit,
            dive_timer,
            links,
            vine_visual,
            vine_damage_timer,
            acc,
        } = self;
        enabled.hash(h);
        region.hash(h);
        element.hash(h);
        guard_dirs.hash(h);
        alliance.hash(h);
        flip.hash(h);
        barrier.hash(h);
        counter_byte.hash(h);
        standing_count.hash(h);
        hit_effect.hash(h);
        panel.hash(h);
        direction.hash(h);
        counter_timer.hash(h);
        hit_mod_base.hash(h);
        hit_mod_final.hash(h);
        hit_mod_by_side.hash(h);
        push_sides.hash(h);
        status_base.hash(h);
        status_final.hash(h);
        bugs.hash(h);
        barrier_weak.hash(h);
        barrier_saved_hmf.hash(h);
        barrier_hp.hash(h);
        barrier_threshold.hash(h);
        secondary_weakness.hash(h);
        secondary_element.hash(h);
        barrier_timer.hash(h);
        status_timers.hash(h);
        self_damage.hash(h);
        self_flags.hash(h);
        target_flags.hash(h);
        parent.hash(h);
        f1.hash(h);
        f2.hash(h);
        bit.hash(h);
        dive_timer.hash(h);
        links.hash(h);
        acc.hash(h);
        if status_base2.is_some() || status_final2.is_some() {
            1u8.hash(h);
            status_base2.hash(h);
            status_final2.hash(h);
        }
        if vine_visual.is_some() {
            2u8.hash(h);
            vine_visual.hash(h);
        }
        if *vine_damage_timer != 0 {
            3u8.hash(h);
            vine_damage_timer.hash(h);
        }
    }
}

/// Indices into `links`: the status visual objects.
pub mod link {
    /// +0x48: confusion stars.
    pub const CONFUSE: usize = 0;
    /// +0x4C: blindness.
    pub const BLIND: usize = 1;
    /// +0x58: ice block.
    pub const FREEZE: usize = 2;
    /// +0x60: bubble.
    pub const BUBBLE: usize = 3;
    /// +0x50 (EXE4's +0x7C): the mark over a body that is under
    /// (`sub_801012C`: EXE5's ripple, EXE4's hole).
    pub const RIPPLE: usize = 4;
}

/// Indices into `status_timers`.
pub mod timer {
    pub const PARALYZE: usize = 0;
    pub const CONFUSE: usize = 1;
    pub const BLIND: usize = 2;
    pub const IMMOBILIZE: usize = 3;
    pub const FLASH: usize = 4;
    /// CollisionData+0x26: holds `f1::SUBMERGED` (0xFFFF =
    /// indefinitely); started by `sub_80101AE`, ended by any hit
    /// (`sub_8010198`) or by `sub_80101C4`.
    pub const SUBMERGED: usize = 5;
    pub const INVULNERABLE: usize = 6;
    pub const FREEZE: usize = 7;
    pub const BUBBLE: usize = 8;
}

#[derive(Clone, Debug, Hash)]
pub struct Collision {
    slots: [CollisionData; SLOTS],
    in_use: u32,
    /// Per-panel registration masks, index y*8+x.
    pub masks: [u32; 40],
}

impl Collision {
    /// The pool at battle start (`sub_801986C`).
    pub fn new() -> Collision {
        let mut slots = [CollisionData::default(); SLOTS];
        for (k, s) in slots.iter_mut().enumerate() {
            s.bit = 0x8000_0000 >> k;
        }
        Collision { slots, in_use: 0, masks: [0; 40] }
    }

    pub fn get(&self, id: CollisionId) -> &CollisionData {
        &self.slots[id.0 as usize]
    }

    pub fn get_mut(&mut self, id: CollisionId) -> &mut CollisionData {
        &mut self.slots[id.0 as usize]
    }

    fn allocate(&mut self) -> Option<CollisionId> {
        let k = (0..SLOTS).find(|&k| self.in_use & (0x8000_0000 >> k) == 0)?;
        self.in_use |= 0x8000_0000 >> k;
        let bit = self.slots[k].bit;
        self.slots[k] = CollisionData { bit, enabled: 1, ..CollisionData::default() };
        Some(CollisionId(k as u8))
    }

    /// Whether slot `id` is allocated.
    pub fn in_use(&self, id: CollisionId) -> bool {
        self.in_use & self.slots[id.0 as usize].bit != 0
    }

    /// `object_freeCollisionData`. Mask bits and fields are left alone.
    pub fn free(&mut self, id: CollisionId) {
        let s = &mut self.slots[id.0 as usize];
        s.enabled = 0;
        self.in_use &= !s.bit;
    }

    /// The union of the high halves of the collision types registered on a
    /// panel (freed slots with stale bits included).
    pub fn panel_self_flags(&self, x: u8, y: u8) -> u32 {
        let mut m = self.masks[(y * 8 + x) as usize];
        let mut acc = 0;
        let mut slot = 0;
        loop {
            let c = m >> 31;
            m <<= 1;
            if c != 0 {
                acc |= self.slots[slot].self_flags & 0xFFFF_0000;
            } else if m == 0 {
                break;
            }
            slot += 1;
        }
        acc
    }

    /// The panels a registration covers, in processing order.
    fn region_panels(&self, content: &Content, field: &field::Field, id: CollisionId) -> Vec<(u8, u8)> {
        let s = &self.slots[id.0 as usize];
        match s.region.map(|h| content.region(h)) {
            None => Vec::new(),
            Some(Region::Panels(offsets)) => {
                let dir: i8 = if s.alliance ^ s.flip == 0 { 1 } else { -1 };
                offsets
                    .iter()
                    .map(|o| ((s.panel.x as i8 + o.dx * dir) as u8, (s.panel.y as i8 + o.dy) as u8))
                    .filter(|&(x, y)| field::is_valid(x, y))
                    .collect()
            }
            Some(Region::Field(cond)) => {
                let mut v = Vec::new();
                for y in 1..=3 {
                    for x in 1..=6 {
                        if field.check(x, y, cond.require, cond.forbid) {
                            v.push((x, y));
                        }
                    }
                }
                v
            }
        }
    }

    /// Whether a registration's region is a whole-field one.
    fn covers_whole_field(&self, content: &Content, id: CollisionId) -> bool {
        matches!(self.slots[id.0 as usize].region.map(|h| content.region(h)), Some(Region::Field(_)))
    }
}

/// Records let go of while still in use: an object freed without freeing
/// its collision record (`object_freeCollisionData` before
/// `object_freeMemory`) keeps the record taken for the rest of the round,
/// and with all [`SLOTS`] taken nothing new can collide. For the replays
/// against the original, which keep no record of its collision pool: what
/// each tick lets go of. (The original lets go of one itself, EXE6's
/// TenguMan's, `sub_80B9F00`; saito frees it.)
#[derive(Clone, Debug, Default)]
pub struct StrayWatch {
    /// The records already let go of, as of the last tick looked at.
    strays: u32,
}

impl StrayWatch {
    /// The kinds of the objects that let go of a record still in use since
    /// the last call (each record said once, as its holder is freed or
    /// takes another).
    pub fn let_go(&mut self, b: &Battle) -> Vec<String> {
        let mut strays = 0;
        let mut out = Vec::new();
        for k in 0..SLOTS as u8 {
            let id = CollisionId(k);
            if !b.collision.in_use(id) {
                continue;
            }
            let Some(holder) = b.collision.get(id).parent else { continue };
            if b.objects.is_allocated(holder) && b.objects.get(holder).collision == Some(id) {
                continue;
            }
            let bit = b.collision.get(id).bit;
            strays |= bit;
            if self.strays & bit == 0 {
                // (A freed object keeps its kind until its slot is taken again.)
                out.push(b.content.defs.kind(b.objects.get(holder).kind).key.to_string());
            }
        }
        self.strays = strays;
        out
    }

    /// A replay's difference for this tick: a record let go of while the
    /// battle still runs, by a kind other than `the_originals` (those the
    /// original's own code lets go of). At the battle's end every object
    /// goes, and nothing is said.
    pub fn difference(&mut self, b: &Battle, the_originals: &[&str]) -> Option<String> {
        let kinds = self.let_go(b);
        if b.is_battle_over() {
            return None;
        }
        let kind = kinds.into_iter().find(|k| !the_originals.contains(&k.as_str()))?;
        Some(format!("collision: {kind} let go of its collision record still in use (freed without object_freeCollisionData)"))
    }
}

impl Default for Collision {
    fn default() -> Collision {
        Collision::new()
    }
}

impl Battle {
    /// `object_createCollisionData`: give `obj` a collision slot. A new
    /// slot is zeroed: no region, and the plain hit spark (the original's
    /// hit effect 0).
    pub fn create_collision(&mut self, obj: ObjectRef) -> Option<CollisionId> {
        let id = self.collision.allocate();
        if let Some(id) = id {
            self.collision.get_mut(id).hit_effect = Some(self.roles().spark(SparkRole::Plain));
        }
        self.objects.get_mut(obj).collision = id;
        id
    }

    /// The registration's own panel as a region (`object_setCollisionRegion`
    /// with 1, what a setup gives every registration).
    pub fn anchor_region(&self) -> Option<RegionHandle> {
        Some(self.roles().region(RegionRole::Anchor))
    }

    /// `object_setupCollisionData`.
    pub fn setup_collision(&mut self, obj: ObjectRef, self_type: CollisionHandle, target_type: CollisionHandle, hit_mod: u8) {
        let o = self.objects.get(obj).clone();
        let Some(id) = o.collision else { return };
        let dimmed = self.is_dimmed();
        let anchor = self.roles().region(RegionRole::Anchor);
        let word = self.game_rules().effects.damage_word.clone();
        let s = self.collision.get_mut(id);
        s.parent = Some(obj);
        s.hit_mod_base = hit_mod;
        s.element = o.element & 0xF;
        s.secondary_element = o.element & 0xF0;
        s.alliance = o.alliance;
        s.flip = o.flip;
        s.panel = o.panel;
        s.region = Some(anchor);
        s.counter_byte = o.stamina as u8;
        s.self_damage = o.damage;
        s.self_flags = self.content.collision_type(self_type, o.alliance).0 | if dimmed { 0x1_0000 } else { 0 };
        let (target_flags, row_offset) = self.content.collision_type(target_type, o.alliance);
        s.target_flags = target_flags;
        // The garbage high byte of any bug code: the table offset the
        // target lookup left in r1.
        let r1 = row_offset + o.alliance as u16 * 4;
        decode_damage_word(s, r1, &word, self.content.defs.roles());
    }

    /// `sub_801A082`: redo the damage and collision-type part of the setup
    /// (after a change of damage or of what the object is).
    pub fn reset_collision_types(&mut self, obj: ObjectRef, self_type: CollisionHandle, target_type: CollisionHandle, hit_mod: u8) {
        let o = self.objects.get(obj);
        let Some(id) = o.collision else { return };
        let (alliance, damage) = (o.alliance, o.damage);
        let dimmed = self.is_dimmed();
        // (`effects.retype`: what it is and what it hits, or what it is
        // alone, EXE5's 0x08016B9E.)
        let alone = self.game_rules().effects.retype == crate::content::RetypeRule::IsAlone;
        let word = self.game_rules().effects.damage_word.clone();
        let (target_flags, row_offset) = self.content.collision_type(target_type, alliance);
        let s = self.collision.get_mut(id);
        s.hit_mod_base = hit_mod;
        s.self_damage = damage;
        s.self_flags = self.content.collision_type(self_type, alliance).0 | if dimmed && !alone { 0x1_0000 } else { 0 };
        if !alone {
            s.target_flags = target_flags;
        }
        // A bug code's garbage high byte is what `battle_isTimeStop` left in
        // r1 (4, or 0x10000 while dimmed); EXE5's, what the target lookup
        // left.
        let r1 = if alone {
            row_offset + alliance as u16 * 4
        } else if dimmed {
            0
        } else {
            4
        };
        decode_damage_word(s, r1, &word, self.content.defs.roles());
    }

    /// `object_presentCollisionData`: clear the accumulators and register.
    pub fn present_collision(&mut self, id: CollisionId) {
        let dimmed = self.is_dimmed();
        let s = self.collision.get_mut(id);
        if !dimmed {
            s.hit_mod_final = 0;
            // (EXE5's clear, 0x08016B22, takes its two by-side bytes too.)
            s.hit_mod_by_side = [0; 2];
            s.push_sides = 0;
            s.guard_dirs = 0;
        }
        s.status_final = None;
        s.status_final2 = None;
        s.acc = Accumulators::default();
        let (bit, self_flags) = (s.bit, s.self_flags);
        let whole_field = self.collision.covers_whole_field(&self.content, id);
        for (x, y) in self.collision.region_panels(&self.content, &self.field, id) {
            self.collision.masks[(y * 8 + x) as usize] |= bit;
            // (The panels attacked this tick, for a reader of the battle.)
            for (side, attack) in ATTACK_OF.iter().enumerate() {
                if self_flags & attack != 0 {
                    self.attacked.panels[side] |= 1 << (y * 8 + x);
                }
            }
            // Whole-field registrations refresh the wrong panel (a no-op).
            if !whole_field {
                self.field.refresh(&self.content.rules().panels, &self.collision, x, y);
            }
        }
    }

    /// `object_removeCollisionData`: unregister and resolve hits.
    pub fn remove_collision(&mut self, id: CollisionId) {
        let bit = self.collision.get(id).bit;
        let whole_field = self.collision.covers_whole_field(&self.content, id);
        for (x, y) in self.removal_panels(id, whole_field) {
            let i = (y * 8 + x) as usize;
            let was = self.collision.masks[i] & bit != 0;
            self.collision.masks[i] &= !bit;
            if whole_field && !was {
                continue;
            }
            self.field.refresh(&self.content.rules().panels, &self.collision, x, y);
            self.pair_test(x, y, id);
            self.convert_panel(x, y, id);
        }
    }

    /// The panels `remove_collision` takes `id` off, in its order: a
    /// whole-field registration's every panel, else its region's.
    fn removal_panels(&self, id: CollisionId, whole_field: bool) -> Vec<(u8, u8)> {
        if whole_field {
            (1..=3u8).flat_map(|y| (1..=6u8).map(move |x| (x, y))).collect()
        } else {
            self.collision.region_panels(&self.content, &self.field, id)
        }
    }

    /// Whether `remove_collision` would test `id` against a registration
    /// on its panels that it hasn't been tested against since it was
    /// presented (one that came onto them after it): only such a test adds
    /// to its hits, so without one its hits are the same before the removal
    /// as after.
    pub(crate) fn removal_tests_another(&self, id: CollisionId) -> bool {
        let s = self.collision.get(id);
        let (bit, tested) = (s.bit, s.acc.pair_tested);
        let whole_field = self.collision.covers_whole_field(&self.content, id);
        self.removal_panels(id, whole_field).into_iter().any(|(x, y)| {
            let m = self.collision.masks[(y * 8 + x) as usize];
            (!whole_field || m & bit != 0) && m & !bit & !tested != 0
        })
    }

    /// `sub_30075FC`.
    fn pair_test(&mut self, x: u8, y: u8, me: CollisionId) {
        if self.paused {
            return;
        }
        let mut m = self.collision.masks[(y * 8 + x) as usize];
        let mut other = 0usize;
        loop {
            let c = m >> 31;
            m <<= 1;
            if c != 0 {
                let o = CollisionId(other as u8);
                let other_bit = self.collision.get(o).bit;
                let my_bit = self.collision.get(me).bit;
                if self.collision.get(me).acc.pair_tested & other_bit == 0 {
                    self.collision.get_mut(me).acc.pair_tested |= other_bit;
                    self.collision.get_mut(o).acc.pair_tested |= my_bit;
                    self.react(me, o);
                    self.react(o, me);
                }
            } else if m == 0 {
                return;
            }
            other += 1;
        }
    }

    /// `sub_3007650`: `r` reacts to `h` if it targets what `h` is.
    fn react(&mut self, r: CollisionId, h: CollisionId) {
        if self.collision.get(r).target_flags & self.collision.get(h).self_flags != 0 {
            let hit = self.resolve_hit(r, h);
            if hit || !self.content.rules().hit_test.filtered_barrier_channel {
                self.accumulate_raw(r, h);
            }
        }
    }

    /// `sub_3007218`: receiver `r` is hit by `h`. Returns `true` when the hit
    /// passes all body-state, guard, air/ground, and invulnerability gates.
    fn resolve_hit(&mut self, r: CollisionId, h: CollisionId) -> bool {
        let hd = *self.collision.get(h);
        let rd = *self.collision.get(r);
        if self.is_dimmed() && !(rd.f1 & f1::HIT_WHILE_DIMMED != 0 || hd.self_flags & 0x1_0000 != 0) {
            return false;
        }
        // (The game's hit test, the reactions section's `hit_test`: EXE5's,
        // 0x0801691C, counts a bubbled body as submerged, elec reaching
        // either, has no FloatShoe test, and its guard breaks to 0x1002.)
        let test = self.content.rules().hit_test;
        let submerged = if test.bubbled_as_submerged { f1::SUBMERGED | f1::BUBBLED } else { f1::SUBMERGED };
        let elec = |element: u8| test.elec_reaches_submerged && element == 3;
        let self_bit = test.float_shoe_needs_self_bit;
        // The hitter's state against the receiver's type.
        let f = hd.f1;
        let rs = rd.self_flags;
        if (!test.attacker_hits_invis_flash && f & 0x202 != 0 && rs & 0x4 == 0)
            || (f & submerged != 0 && rs & 0x1008 == 0 && !elec(rd.element))
            || (f & f1::SHADOW != 0 && rs & 0x0C00_3000 == 0)
            || f & f1::UNTOUCHABLE != 0
            || (self_bit && f & 0x20 != 0 && rs & 0x80 == 0)
        {
            return false;
        }
        // The receiver's state against the hitter's type (EXE4's leaves its
        // untouchable state to the invulnerable test, after the guard).
        let f = rd.f1;
        let hs = hd.self_flags;
        if (f & 0x202 != 0 && hs & 0x4 == 0)
            || (f & submerged != 0 && hs & 0x1008 == 0 && !elec(hd.element))
            || (f & f1::SHADOW != 0 && hs & 0x3000 == 0)
            || (!test.guard_before_untouchable && f & f1::UNTOUCHABLE != 0)
            || (self_bit && f & 0x20 != 0 && hs & 0x80 == 0)
        {
            return false;
        }
        // Guard.
        if rd.f1 & f1::GUARD != 0 && !(test.element_5_bypasses_guard && hd.element == 5) {
            let brk = if hs & 0x4000 != 0 { 0x1002 } else { test.guard_breaks_to };
            if hs & brk == 0 {
                let hm = self.collision.get_mut(h);
                hm.acc.hit_flags |= 1;
                hm.acc.hit_flags_by_flip[rd.flip as usize & 1] |= 1;
                let mut flags = hs & !0x10;
                if let Some(bits) = self.content.rules().push_reading.collision_pushes {
                    flags &= !bits.all_mask();
                }
                // (EXE5's mask is 0x0C004000: the same here, where its
                // guard has broken to every type with 0x1000.)
                if flags & 0x0C00_5000 == 0 {
                    let mark = if test.guard_marks_direction { 1 << hd.flip } else { 1 };
                    self.collision.get_mut(r).guard_dirs |= mark;
                    flags |= 0x2_0000;
                }
                let rm = self.collision.get_mut(r);
                rm.acc.hit_flags |= flags;
                rm.acc.hit_flags_by_flip[hd.flip as usize & 1] |= flags;
                return false;
            }
        }
        // Air/ground.
        if (rs & 0x0010_0000 != 0 && hs & 0x8000 != 0) || (rs & 0x8000 != 0 && hs & 0x0010_0000 != 0) {
            return false;
        }
        if rd.f1 & f1::INVULNERABLE != 0 || (test.guard_before_untouchable && rd.f1 & f1::UNTOUCHABLE != 0) {
            return false;
        }
        let rm = self.collision.get_mut(r);
        rm.acc.hit_by |= hd.bit;
        // EXE2 `0x030074BA..0x030074BC` & EXE3 `0x03007064..0x03007066`:
        // element-5 (drain/direct/wind-push/status) attacks strip attacker category bits
        // (`0xFE000000` in ROM; `0xFF800000` here) so they never trigger AntiDmg.
        let hit_flags = if test.element_5_bypasses_guard && hd.element == 5 { hs & !0xFF80_0000 } else { hs };
        rm.acc.hit_flags |= hit_flags;
        rm.acc.hit_flags_by_flip[hd.flip as usize & 1] |= hit_flags;
        rm.acc.damage_elements |= hd.secondary_element;
        if hd.status_base.is_some() {
            rm.status_final = hd.status_base;
            rm.status_final2 = hd.status_base2;
        } else if hd.status_base2.is_some() {
            rm.status_final2 = hd.status_base2;
        }
        // An object that isn't a body (an attack) touching a body that
        // isn't invulnerable: the type of the panel under the body does what
        // its `hit` says (EXE6's ice: an aqua attack freezes the body; EXE5
        // has none, docs/design/exe5-map.md §15.3 item 4).
        if hs & 0x0C00_0000 != 0
            && rs & 0x0C00_0000 == 0
            && hd.status_timers[timer::INVULNERABLE] == 0
            && rd.acc.hit_flags & 1 == 0
            && let Some(kind) = self.field.panel(hd.panel.x, hd.panel.y).map(|p| p.kind)
            && let Some(body) = hd.parent
        {
            self.call_panel(kind, saito_content_api::PanelCall::Hit { body, element: rd.element });
        }
        let c = hd.counter_byte;
        let counter_hits = self.game_rules().counter_hits;
        let emotion_enabled = self.game_rules().emotion.enabled;
        let counter_counts = self.game_rules().emotion.hit_mood == crate::content::HitMood::CounterCounts;
        let max_index_hit_mod = matches!(self.game_rules().hit_modifier, crate::content::HitModifierMode::MaxIndexTable { .. });
        let armor_halve = rd
            .parent
            .filter(|&p| self.objects.get(p).actor.is_some_and(|a| self.actors.get(a).actor_type == crate::actor::ActorType::Player))
            .is_some_and(|p| self.form(self.objects.get(p).alliance as usize & 1).traits.has(crate::content::FormTraits::ARMOR_HALVE_NON_WEAK));
        let rm = self.collision.get_mut(r);
        if counter_hits && rm.counter_timer != 0 && c & 0x7F != 0 && c & 0x80 == 0 {
            rm.acc.hit_flags |= 0x40;
            rm.acc.hit_flags_by_flip[hd.flip as usize & 1] |= 0x40;
        }
        // What the hit wears off the mood: the byte's low seven bits, but
        // on a counter hit what the counter puts in the register they're
        // read from: none past EXE6's mark (0x8000), 0x7F of EXE4's 0xFF
        // (the rules' `emotion.hit_mood`).
        if emotion_enabled {
            let mut mood_damage = (c & 0x7F) as u16;
            if c & 0x80 == 0 && c & 0x7F != 0 {
                if counter_hits && rm.counter_timer != 0 {
                    if counter_counts {
                        // EXE4's 0x08012C22: the counter counts 0xFF.
                        rm.acc.counter = rm.acc.counter.wrapping_add(0xFF);
                        mood_damage = 0x7F;
                    } else {
                        rm.acc.counter = 0x8000;
                        mood_damage = 0;
                    }
                } else {
                    rm.acc.counter = rm.acc.counter.wrapping_add((c & 0x7F) as u16);
                }
            }
            rm.acc.mood_damage = rm.acc.mood_damage.wrapping_add(mood_damage);
        }
        if hs & 0x100 != 0 {
            rm.acc.drain_hits = rm.acc.drain_hits.wrapping_add(1);
        }
        if max_index_hit_mod {
            rm.hit_mod_final = rm.hit_mod_final.max(hd.hit_mod_base);
            let slot = &mut rm.hit_mod_by_side[hd.flip as usize & 1];
            *slot = (*slot).max(hd.hit_mod_base);
        } else {
            rm.hit_mod_final |= hd.hit_mod_base;
            // EXE5 also keeps it by the hitter's flip (0x08016AA6: the hitter's
            // collision's +5, not its side's +4).
            rm.hit_mod_by_side[hd.flip as usize & 1] |= hd.hit_mod_base;
        }
        if hd.bugs & 0xFF != 0 {
            rm.acc.inflicted_bugs = hd.bugs;
        }
        // Multiplier.
        // (The hit kernel's table; EXE1 Armor takes 1x weakness instead of 2x.)
        let w1 = if armor_halve {
            0
        } else {
            self.content
                .rules()
                .element_weakness
                .get(rd.element as usize)
                .and_then(|row| row.get(hd.element as usize))
                .copied()
                .unwrap_or(0)
        };
        let w2 = (rd.secondary_weakness & hd.secondary_element != 0 || (rd.secondary_weakness == 0x80 && hs & 0x2000 != 0))
            as u8;
        let mut m = 1 + w1 + w2;
        rm.acc.damage_multiplier = rm.acc.damage_multiplier.max(m - 1);
        let thaw = rd.f1 & f1::FROZEN != 0 && (rm.acc.hit_flags & 2 != 0 || hd.secondary_element == 0x10);
        if thaw {
            m += 1;
        }
        // (EXE6's bubble; EXE5's kernel has none: its flag 0x80000000 is a
        // body under the sea's surface, `hit_test.bubbled_as_submerged`,
        // whose elec hits its panel doubles.)
        if !test.bubbled_as_submerged && rd.f1 & f1::BUBBLED != 0 && hd.element == 3 {
            m += 1;
        }
        rm.acc.exclamation = m - 1;
        if hd.element == 3 {
            rm.acc.elec_damage = rm.acc.elec_damage.wrapping_add(hd.self_damage);
        }
        let e = (hd.element as usize).min(5);
        rm.acc.element_damage[e] = rm.acc.element_damage[e].wrapping_add(hd.self_damage.wrapping_mul(m as u16));
        let bonus = self.panel_bonus(&rd, &hd);
        let rm = self.collision.get_mut(r);
        if bonus {
            rm.acc.element_damage[0] = rm.acc.element_damage[0].wrapping_add(hd.self_damage);
        }
        if thaw {
            if let Some(p) = rd.parent {
                crate::kinds::thaw(self, p);
            }
        }
        true
    }

    /// Whether a hit of `hd`'s counts once more as null damage on `rd`'s
    /// panel: by the panel type's rule, `doubles` (EXE6's fire on grass,
    /// `applyHeatOnGrassDamage_300766c`; EXE5's 0x08016AF6 and elec on its
    /// sea; EXE4's 0x08012CF2 and elec on ice).
    fn panel_bonus(&self, rd: &CollisionData, hd: &CollisionData) -> bool {
        let Some(p) = self.field.panel(rd.panel.x, rd.panel.y) else { return false };
        self.content.rules().panels.rule(p.kind).doubles == Some(hd.element)
    }

    /// `sub_3007692`: the unfiltered channel barriers look at. (EXE5's,
    /// 0x08017494, has no FloatShoe test.)
    fn accumulate_raw(&mut self, r: CollisionId, h: CollisionId) {
        let hd = *self.collision.get(h);
        let rd = *self.collision.get(r);
        if self.is_dimmed() && !(rd.f1 & f1::HIT_WHILE_DIMMED != 0 || hd.self_flags & 0x1_0000 != 0) {
            return;
        }
        let self_bit = self.content.rules().hit_test.float_shoe_needs_self_bit;
        if self_bit && ((hd.f1 & 0x20 != 0 && rd.self_flags & 0x80 == 0) || (rd.f1 & 0x20 != 0 && hd.self_flags & 0x80 == 0)) {
            return;
        }
        let bonus = self.panel_bonus(&rd, &hd);
        let rm = self.collision.get_mut(r);
        rm.acc.raw_hit_flags |= hd.self_flags;
        rm.acc.raw_elements |= hd.secondary_element;
        let e = (hd.element as usize).min(5);
        rm.acc.raw_element_damage[e] = rm.acc.raw_element_damage[e].wrapping_add(hd.self_damage);
        if bonus {
            rm.acc.raw_element_damage[0] = rm.acc.raw_element_damage[0].wrapping_add(hd.self_damage);
        }
    }

    /// `sub_3007708`: hitboxes passing over panels convert them.
    fn convert_panel(&mut self, x: u8, y: u8, id: CollisionId) {
        if self.paused {
            return;
        }
        let s = self.collision.get(id);
        if s.self_flags == 0 || s.self_flags & 0x0C00_0000 != 0 {
            return;
        }
        let e = s.element;
        let Some(p) = self.field.panel(x, y) else { return };
        // (EXE6: fire on grass, aqua on volcano, wood on roads; EXE5's
        // 0x08016D14 the same with lava and magnet.)
        let cleared_by = self.content.rules().panels.rule(p.kind).cleared_by;
        if cleared_by == Some(e) {
            self.set_panel_type(x, y, self.content.rules().panels.roles.normal);
        }
    }

    /// `object_updateCollisionPanels`: move the anchor to the object's panel
    /// and record the direction of the move, as the game puts it (the
    /// reactions section's `move_direction`: EXE6's `sub_800E994`, EXE4's
    /// 0x0800AF90).
    pub fn update_collision_panels(&mut self, obj: ObjectRef) {
        let o = self.objects.get(obj);
        let Some(id) = o.collision else { return };
        let (new, alliance) = (o.panel, o.alliance);
        let rule = self.content.rules().move_direction;
        let s = self.collision.get_mut(id);
        s.direction = rule.of(s.panel, new, alliance);
        s.panel = new;
    }
}

/// `sub_8019F44`: decode a damage word (the rule `effects.damage_word`):
/// the damage under its mask, doubled with 0x8000, then its flag bits in
/// the game's order; `r1` is what the caller left there, a row-offset bug
/// code's high byte.
fn decode_damage_word(s: &mut CollisionData, r1: u16, word: &DamageWord, roles: &crate::content::Roles) {
    if word.plain {
        return;
    }
    let d = s.self_damage;
    s.self_damage = d & word.damage;
    if let Some(bit) = word.double_bit
        && bit != 0
        && d & bit != 0
    {
        s.self_damage = s.self_damage.wrapping_mul(2);
    }
    for f in &word.flags {
        if d & f.bit == 0 {
            continue;
        }
        if let Some(role) = f.status {
            s.status_base = Some(roles.status(role));
        }
        if let Some(m) = f.hit_modifier {
            s.hit_mod_base = m;
        }
        if let Some(code) = f.bug {
            s.bugs = if f.bug_high_row { (r1 << 8).wrapping_add(code) } else { code };
        }
        if f.stop {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::battle_flags;
    use crate::content::{HitTest, testing};
    use std::sync::Arc;

    /// The test content's hit test (EXE6's guard: it breaks to 0x2), and one
    /// whose guard breaks to 0x1002 (EXE5's).
    fn tests() -> [HitTest; 2] {
        let plain = testing::rules().hit_test;
        assert_eq!(plain.guard_breaks_to, 0x0002);
        [plain, HitTest { guard_breaks_to: 0x1002, ..plain }]
    }

    /// A fight on the test content whose arena tests hits by `test`: the
    /// battle and its two navis' collisions (side 0's, side 1's).
    fn fight(test: HitTest) -> (Battle, [CollisionId; 2]) {
        let mut c: Content = testing::build();
        c.define().unwrap_or_else(|e| panic!("{e}"));
        {
            let rules = c.rules_mut();
            rules.hit_test = test;
        }
        let c = Arc::new(c);
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&c));
        crate::content::testing::on(&mut setup, &c);
        let mut b = Battle::new(setup, c);
        b.spawn_actors();
        b.run_objects();
        b.round.flags |= battle_flags::FIGHTING;
        let ids = [0, 1].map(|side| {
            let p = b.player(side).unwrap();
            b.objects.get(p).collision.unwrap()
        });
        (b, ids)
    }

    /// Side 1's guarding navi hit by side 0's navi as an attack of types
    /// `types`: whether the guard held (the hitter told it was guarded).
    fn guarded(test: HitTest, types: u32) -> bool {
        let (mut b, [h, r]) = fight(test);
        b.collision.get_mut(r).f1 |= f1::GUARD;
        b.collision.get_mut(h).self_flags = types;
        b.collision.get_mut(h).f1 = 0;
        b.resolve_hit(r, h);
        b.collision.get(h).acc.hit_flags & 1 != 0
    }

    /// docs/design/exe5-map.md §15.11: EXE5's guard breaks on type 0x1000
    /// whatever 0x4000 (EXE6's only with it); with both, either breaks.
    /// (EXE5's guarded-direction mask, 0x0C004000 to EXE6's 0x0C005000,
    /// differs only for a hit of 0x1000, which EXE5's guard never holds.)
    #[test]
    fn exe5_guard_breaks_on_0x1000() {
        let [breaks_to_2, breaks_to_1002] = tests();
        assert!(guarded(breaks_to_2, 0x8000_1000));
        assert!(!guarded(breaks_to_1002, 0x8000_1000));
        assert!(!guarded(breaks_to_2, 0x8000_5000));
        assert!(!guarded(breaks_to_1002, 0x8000_5000));
        assert!(guarded(breaks_to_2, 0x8000_0000));
        assert!(guarded(breaks_to_1002, 0x8000_0000));
    }

    /// docs/design/exe4-map.md §18 item 5: EXE4's kernel tests an untouchable
    /// receiver with the invulnerable one, after its guard, which still turns
    /// a hit aside; EXE6's before (no hit at all). Neither damages it.
    #[test]
    fn an_untouchable_guard_turns_hits_aside_where_the_rules_say() {
        let outcome = |after: bool| {
            let (mut b, [h, r]) = fight(HitTest { guard_before_untouchable: after, ..tests()[1] });
            b.collision.get_mut(r).f1 |= f1::GUARD | f1::UNTOUCHABLE;
            b.collision.get_mut(h).self_flags = 0x8000_0000;
            b.collision.get_mut(h).f1 = 0;
            b.resolve_hit(r, h);
            (b.collision.get(h).acc.hit_flags & 1 != 0, b.collision.get(r).acc.hit_flags & 0x2_0000 != 0)
        };
        assert_eq!(outcome(false), (false, false));
        assert_eq!(outcome(true), (true, true));
        // Without a guard, untouchable either way.
        let (mut b, [h, r]) = fight(HitTest { guard_before_untouchable: true, ..tests()[1] });
        b.collision.get_mut(r).f1 |= f1::UNTOUCHABLE;
        b.collision.get_mut(h).self_flags = 0x8000_0000;
        b.collision.get_mut(h).f1 = 0;
        b.resolve_hit(r, h);
        assert_eq!(b.collision.get(r).acc.hit_flags, 0);
    }

    /// docs/design/exe4-map.md §18 item 4: a hit counts once more on a body
    /// standing on a panel whose type doubles its element: the test
    /// content's grass fire (EXE6's), and ice elec as EXE4's states it.
    #[test]
    fn a_panel_doubles_its_types_element() {
        let (mut b, [h, r]) = fight(tests()[0]);
        let bonus = |b: &Battle, element: u8| {
            let mut hd = *b.collision.get(h);
            hd.element = element;
            b.panel_bonus(b.collision.get(r), &hd)
        };
        let p = b.collision.get(r).panel;
        b.set_panel_type(p.x, p.y, crate::content::testing::panel("grass"));
        assert_eq!((bonus(&b, 1), bonus(&b, 3)), (true, false));
        b.set_panel_type(p.x, p.y, crate::content::testing::panel("ice"));
        assert_eq!((bonus(&b, 1), bonus(&b, 3)), (false, false), "the test content's ice doubles nothing");
        let mut c = (*b.content).clone();
        c.rules_mut().panels.types[crate::content::testing::panel("ice").0 as usize].doubles = Some(3);
        b.content = Arc::new(c);
        assert_eq!((bonus(&b, 1), bonus(&b, 3)), (false, true));
    }

    /// docs/design/exe4-map.md §18 item 1: a move's direction as the game
    /// puts it. EXE6's and EXE5's by the side (back and forward swap for
    /// side 1; two panels ahead is other), EXE4's whatever the side (across
    /// before up and down, never other).
    #[test]
    fn a_moves_direction_is_the_games() {
        use crate::content::MoveDirection::{Absolute, BySide};
        let p = |x, y| PanelPos { x, y };
        let from = p(3, 2);
        let moves = [p(2, 2), p(4, 2), p(3, 1), p(3, 3), p(5, 2), p(1, 2), p(4, 3), p(3, 2)];
        let by = |rule: crate::content::MoveDirection, side| moves.map(|to| rule.of(from, to, side));
        // (The other side's mirrored: as side 0's (the canonical side's,
        // `CANONICAL_SIDE`), two panels left is ahead, other; two right
        // back.)
        if saito_content_api::CANONICAL_SIDE == 0 {
            assert_eq!(by(BySide, 0), [3, 4, 1, 2, 5, 3, 5, 0]);
            assert_eq!(by(BySide, 1), [4, 3, 1, 2, 3, 5, 5, 0]);
        } else {
            assert_eq!(by(BySide, 1), [4, 3, 1, 2, 5, 4, 5, 0]);
            assert_eq!(by(BySide, 0), [3, 4, 1, 2, 4, 5, 5, 0]);
        }
        assert_eq!(by(Absolute, 0), [3, 4, 1, 2, 4, 3, 4, 0]);
        assert_eq!(by(Absolute, 1), [3, 4, 1, 2, 4, 3, 4, 0]);
    }

    /// A body off the field moves by the panels' whole difference, as the
    /// game subtracts two unsigned bytes in 32 bits (EXE4's 0x0800AF90 after
    /// the `ldrb`s at 0x08012D9E, EXE6's `sub_800E994` after 0x0801A050's).
    /// An EXE4 navi stepping from X 128 to 127 moves left; it overflowed a
    /// signed byte.
    #[test]
    fn an_off_field_move_is_the_bytes_difference() {
        use crate::content::MoveDirection::{Absolute, BySide};
        let p = |x| PanelPos { x, y: 2 };
        let c = saito_content_api::CANONICAL_SIDE;
        let back = if c == 0 { 3 } else { 4 };
        assert_eq!(Absolute.of(p(128), p(127), 0), 3);
        assert_eq!(Absolute.of(p(0), p(200), 0), 4);
        assert_eq!(Absolute.of(p(200), p(0), 0), 3);
        assert_eq!(BySide.of(p(0), p(200), c), 5);
        assert_eq!(BySide.of(p(200), p(0), c), back);
    }

    #[test]
    fn plain_damage_word_passes_raw_damage_unmasked_and_undoubled() {
        let (mut b, [h, _r]) = fight(tests()[0]);
        let obj = b.collision.get(h).parent.unwrap();

        // Default EXE4–6 mode: 0x8000 doubles and damage is masked to 0x3FF/0x7FF.
        let mut s = CollisionData { self_damage: 0x8032, ..CollisionData::default() };
        decode_damage_word(&mut s, 0, &b.game_rules().effects.damage_word, b.roles());
        assert_eq!(s.self_damage, 100);

        // Plain mode: raw u16 passes unchanged without bitmask stripping or 0x8000 doubling.
        let mut c = (*b.content).clone();
        c.rules_mut().effects.damage_word = crate::content::DamageWord::plain();
        b.content = Arc::new(c);
        let mut s_plain = CollisionData { self_damage: 0x8123, ..CollisionData::default() };
        decode_damage_word(&mut s_plain, 0, &b.game_rules().effects.damage_word, b.roles());
        assert_eq!((s_plain.self_damage, s_plain.status_base), (0x8123, None));

        let self_t = b.roles().collision(crate::content::CollisionRole::Navi);
        let target_t = b.roles().collision(crate::content::CollisionRole::NaviTarget);
        b.objects.get_mut(obj).damage = 0x8123;
        b.setup_collision(obj, self_t, target_t, 0);
        assert_eq!(b.collision.get(h).self_damage, 0x8123);
        assert_eq!(b.collision.get(h).status_base, None);

        // Also test show_used_chip with plain = true vs default doubling.
        let chip = b
            .content
            .defs
            .chips
            .iter()
            .enumerate()
            .find(|(_, d)| d.record.flags.has(crate::content::ChipFlags::HAS_DAMAGE))
            .map(|(i, _)| saito_content_api::ChipHandle(i as u16))
            .expect("content has a damaging chip");
        b.show_used_chip(0, chip, 0x8123, 10);
        assert_eq!(b.used_chips[0].unwrap().damage, 0x8123);
        assert!(!b.used_chips[0].unwrap().doubled);

        // used_chip_ticks = 0 suppresses remote non-dimming chip naming (EXE1 / OSS).
        let mut c_zero = (*b.content).clone();
        c_zero.rules_mut().effects.used_chip_ticks = 0;
        b.content = Arc::new(c_zero);
        b.used_chips = [None; 2];
        b.show_used_chip(0, chip, 80, 0);
        assert_eq!(b.used_chips[0], None);

        // double_bit = None disables doubling while still applying the damage mask.
        let mut c2 = (*b.content).clone();
        c2.rules_mut().effects.damage_word.plain = false;
        c2.rules_mut().effects.damage_word.damage = 0x0FFF;
        c2.rules_mut().effects.damage_word.double_bit = None;
        b.content = Arc::new(c2);
        let mut s_nodbl = CollisionData { self_damage: 0x8123, ..CollisionData::default() };
        decode_damage_word(&mut s_nodbl, 0, &b.game_rules().effects.damage_word, b.roles());
        assert_eq!(s_nodbl.self_damage, 0x0123);
    }

    #[test]
    fn max_index_table_hit_modifier_merges_by_max() {
        use crate::content::{HitModifierEntry, HitModifierMode};
        use saito_content_api::CoreApi;

        let (mut b, [h, r]) = fight(tests()[0]);
        let mut c = (*b.content).clone();
        c.rules_mut().hit_modifier = HitModifierMode::MaxIndexTable {
            table: vec![
                HitModifierEntry::default(),
                HitModifierEntry { flinch: true, flash: true, ..Default::default() },
                HitModifierEntry { flinch: true, flash: true, ignores_super_armor: true, ..Default::default() },
            ],
            read_pushes: false,
            flinch_min_damage: 0,
            dimmed_reactions: false,
            damage_breaks_freeze: false,
        };
        b.content = Arc::new(c);

        b.collision.get_mut(h).self_flags = 0x8000_0000;
        b.collision.get_mut(h).self_damage = 10;
        b.collision.get_mut(h).f1 = 0;

        // First hit with index 2, second hit with index 5, third hit with index 3:
        // Bitfield OR would give 2 | 5 | 3 = 7; MaxIndexTable must give max(2, 5, 3) = 5.
        for hm in [2u8, 5, 3] {
            b.collision.get_mut(h).hit_mod_base = hm;
            b.resolve_hit(r, h);
        }
        assert_eq!(b.collision.get(r).hit_mod_final, 5);
        assert_eq!(b.collision.get(r).hit_mod_by_side[0], 5);

        // CoreApi::add_hit_mod / add_final_hit_mod also merge by max.
        let r_obj = b.collision.get(r).parent.unwrap();
        b.add_final_hit_mod(r_obj, 4);
        assert_eq!(b.collision.get(r).hit_mod_final, 5);
        b.add_hit_mod(r_obj, 6);
        assert_eq!(b.collision.get(r).hit_mod_final, 6);
        assert_eq!(b.collision.get(r).hit_mod_by_side, [6, 6]);
    }

    #[test]
    fn dual_status_slots_propagate_clear_and_affect_digest() {
        let (mut b, [h, r]) = fight(tests()[0]);
        let base_digest = b.digest();

        let s1 = b.roles().status(crate::content::StatusRole::CounterParalysis);
        let s2 = b.roles().status(crate::content::StatusRole::DamageWordParalysis);
        b.collision.get_mut(h).self_flags = 0x8000_0000;
        b.collision.get_mut(h).self_damage = 10;
        b.collision.get_mut(h).f1 = 0;
        b.collision.get_mut(h).status_base = Some(s1);
        b.collision.get_mut(h).status_base2 = Some(s2);
        assert_ne!(b.digest(), base_digest, "setting status_base2 must affect battle digest");

        b.resolve_hit(r, h);
        assert_eq!(b.collision.get(r).status_final, Some(s1));
        assert_eq!(b.collision.get(r).status_final2, Some(s2));

        // Presenting clears both status_final and status_final2.
        b.present_collision(r);
        assert_eq!(b.collision.get(r).status_final, None);
        assert_eq!(b.collision.get(r).status_final2, None);
    }

    #[test]
    fn disabled_counter_hits_and_emotions_suppress_counter_and_mood() {
        let (mut b, [h, r]) = fight(tests()[0]);
        let mut c = (*b.content).clone();
        c.rules_mut().counter_hits = false;
        c.rules_mut().emotion = crate::content::EmotionRules::disabled();
        b.content = Arc::new(c);

        // open_counter_window is a no-op when counter_hits is false.
        let r_obj = b.collision.get(r).parent.unwrap();
        crate::kinds::player::actions::open_counter_window(&mut b, r_obj, 16);
        assert_eq!(b.collision.get(r).counter_timer, 0);

        // Even if counter_timer is manually non-zero, resolve_hit produces no 0x40 flag,
        // no counter accumulation, and no mood damage.
        b.collision.get_mut(r).counter_timer = 10;
        b.collision.get_mut(h).self_flags = 0x8000_0000;
        b.collision.get_mut(h).self_damage = 50;
        b.collision.get_mut(h).counter_byte = 1;
        b.collision.get_mut(h).f1 = 0;
        b.resolve_hit(r, h);
        assert_eq!(b.collision.get(r).acc.hit_flags & 0x40, 0);
        assert_eq!(b.collision.get(r).acc.counter, 0);
        assert_eq!(b.collision.get(r).acc.mood_damage, 0);
    }

    #[test]
    fn element_5_bypasses_guard_only_when_rule_enabled() {
        let check = |bypass: bool| {
            let (mut b, [h, r]) = fight(HitTest { element_5_bypasses_guard: bypass, ..tests()[0] });
            b.collision.get_mut(r).f1 |= f1::GUARD;
            b.collision.get_mut(h).self_flags = 0x8000_0000;
            b.collision.get_mut(h).element = 5;
            b.collision.get_mut(h).self_damage = 40;
            b.collision.get_mut(h).f1 = 0;
            b.resolve_hit(r, h);
            b.collision.get(r).acc.hit_flags & 0x2_0000 != 0
        };
        assert!(check(false), "guard blocks element 5 by default (EXE4-6)");
        assert!(!check(true), "element_5_bypasses_guard skips guard for element 5 (EXE3)");
    }

    #[test]
    fn convert_panel_skips_nothing_collision() {
        let (mut b, [h, r]) = fight(tests()[0]);
        let p = b.collision.get(r).panel;
        let grass = crate::content::testing::panel("grass");
        b.set_panel_type(p.x, p.y, grass);
        b.collision.get_mut(h).self_flags = 0;
        b.collision.get_mut(h).element = 1; // fire
        b.collision.get_mut(h).panel = p;
        b.convert_panel(p.x, p.y, h);
        assert_eq!(b.field.panel(p.x, p.y).unwrap().kind, grass, "self_flags == 0 must not erase Grass");

        b.collision.get_mut(h).self_flags = 0x8000_0000;
        b.convert_panel(p.x, p.y, h);
        assert_ne!(b.field.panel(p.x, p.y).unwrap().kind, grass, "attack Fire hitbox must convert Grass");
    }

    #[test]
    fn guard_strips_collision_pushes_except_element_5_bypass() {
        let setup = |element: u8| {
            let (mut b, [h, r]) = fight(HitTest { element_5_bypasses_guard: true, ..tests()[0] });
            let mut c = (*b.content).clone();
            c.rules_mut().push_reading.collision_pushes = Some(crate::content::CollisionPushBits { right: 0x0400, left: 0x0800, actor_right: 0, actor_left: 0, obstacles_only: false });
            b.content = Arc::new(c);
            b.collision.get_mut(r).f1 |= f1::GUARD;
            b.collision.get_mut(h).self_flags = 0x8000_0400;
            b.collision.get_mut(h).element = element;
            b.collision.get_mut(h).f1 = 0;
            b.resolve_hit(r, h);
            (b.collision.get(r).guard_dirs, b.collision.get(r).acc.hit_flags)
        };
        let (gd0, hf0) = setup(0);
        assert_ne!(gd0, 0, "element 0 push blocked by Guard");
        assert_eq!(hf0 & 0x0400, 0, "Guard strips collision_pushes bit when blocking");

        let (gd5, hf5) = setup(5);
        assert_eq!(gd5, 0, "element 5 bypasses Guard");
        assert_eq!(hf5 & 0x0400, 0x0400, "element 5 preserves collision_pushes bit through Guard");
        assert_eq!(hf5 & 0xFF80_0000, 0, "element 5 strips attacker category bits (0xFE000000 in ROM) so drain/wind never triggers AntiDmg");
    }

    #[test]
    fn filtered_barrier_channel_gates_raw_damage_and_flags() {
        let run = |filtered: bool, recv_f1: u32, hit_flags: u32| {
            let (mut b, [h, r]) = fight(HitTest { filtered_barrier_channel: filtered, ..tests()[1] });
            b.collision.get_mut(r).target_flags = 0x8000_0000;
            b.collision.get_mut(r).f1 = recv_f1;
            b.collision.get_mut(h).self_flags = hit_flags;
            b.collision.get_mut(h).self_damage = 60;
            b.collision.get_mut(h).f1 = 0;
            b.react(r, h);
            let acc = b.collision.get(r).acc;
            (acc.raw_element_damage[0], acc.raw_hit_flags)
        };

        // Default (EXE4-6): unfiltered raw channel feeds barriers even while Invis.
        assert_eq!(run(false, f1::INVISIBLE, 0x8000_0000), (60, 0x8000_0000));
        assert_eq!(run(false, f1::INVISIBLE, 0x8000_0020), (60, 0x8000_0020));

        // EXE3 (`filtered_barrier_channel = true`): non-piercing hits never reach raw barrier channel.
        assert_eq!(run(true, f1::INVISIBLE, 0x8000_0000), (0, 0), "non-piercing hit while Invis must not feed raw");
        assert_eq!(run(true, f1::INVISIBLE, 0x8000_0020), (0, 0), "non-piercing Wind while Invis must not feed raw");
        assert_eq!(run(true, f1::FLASHING, 0x8000_0000), (0, 0), "non-piercing hit while Flashing must not feed raw");
        assert_eq!(run(true, f1::INVISIBLE, 0x8000_0004), (60, 0x8000_0004), "piercing hit while Invis feeds raw");

        assert_eq!(run(true, f1::SHADOW, 0x8000_0000), (0, 0), "non-sword hit while Shadow must not feed raw");
        assert_eq!(run(true, f1::SHADOW, 0x8000_2000), (60, 0x8000_2000), "sword hit while Shadow feeds raw");

        assert_eq!(run(true, f1::SUBMERGED, 0x8000_0000), (0, 0), "non-thrown hit while Mole must not feed raw");
        assert_eq!(run(true, f1::SUBMERGED, 0x8000_0008), (60, 0x8000_0008), "thrown hit while Mole feeds raw");

        assert_eq!(run(true, f1::GUARD, 0x8000_0000), (0, 0), "non-breaking hit into Guard must not feed raw");
        assert_eq!(run(true, f1::GUARD, 0x8000_0002), (60, 0x8000_0002), "breaking hit into Guard feeds raw");
    }

    #[test]
    fn attacker_hits_invis_flash_keeps_hurtbox_for_attackers_without_damaging_target() {
        let run = |attacker_hits: bool, target_f1: u32| {
            let (mut b, [attack, body]) = fight(HitTest { attacker_hits_invis_flash: attacker_hits, ..tests()[0] });
            b.collision.get_mut(attack).self_flags = 0x8000_0000;
            b.collision.get_mut(attack).target_flags = 0x0421_0000;
            b.collision.get_mut(attack).self_damage = 40;
            b.collision.get_mut(attack).f1 = 0;

            b.collision.get_mut(body).self_flags = 0x0421_0000;
            b.collision.get_mut(body).target_flags = 0x8000_0000;
            b.collision.get_mut(body).self_damage = 0;
            b.collision.get_mut(body).f1 = target_f1;

            b.react(attack, body);
            b.react(body, attack);
            (
                b.collision.get(attack).acc.hit_flags,
                b.collision.get(body).acc.hit_flags,
                b.collision.get(body).acc.element_damage[0],
            )
        };

        // Default (EXE2–6): attacks pass through Invis and Mercy Flash without registering a hit.
        assert_eq!(run(false, f1::INVISIBLE), (0, 0, 0));
        assert_eq!(run(false, f1::FLASHING), (0, 0, 0));

        // EXE1 / OSS (`attacker_hits_invis_flash = true`): attacks register a hit on the target's hurtbox,
        // while the target still takes zero damage and zero hit flags.
        assert_eq!(run(true, f1::INVISIBLE), (0x0421_0000, 0, 0));
        assert_eq!(run(true, f1::FLASHING), (0x0421_0000, 0, 0));
    }
}
