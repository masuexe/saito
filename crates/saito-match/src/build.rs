//! A build: one player's side of a match of a game, made and kept to be
//! played (saito's build screens). What those screens ask of the game is
//! here, with no screen's code and no word a player reads:
//!
//! - **The game's builds** ([`Builds`], read from the game's own data, its
//!   rules/builds module): the game's versions as groups ([`Group`],
//!   docs/design/versions.md §2.2: a build is of none, and what each group
//!   holds is the rulesets' to read), in the order every list shows them; a
//!   new build from a group ([`Builds::new_build`]: the game's navi that
//!   changes form, the forms its facts offer of the group's version, the
//!   folder a new save of the game starts with); the facts of forms a build
//!   chooses ([`Builds::form_choices`]: EXE6's Cybeast and Crosses, EXE4's
//!   and EXE5's souls, of either version); a build's
//!   other choices, each of a few presets that set their facts together
//!   ([`Choice`]: EXE4's and EXE5's light or dark MegaMan; a navi the choice
//!   isn't of has none of it); a list whose entries go in slots ([`Slots`]:
//!   EXE4's patch cards, each in its own); and the facts no build states, kept at the
//!   rules' defaults ([`Builds::as_built`]: every build plays at the most
//!   its game allows).
//! - **A build checked** ([`Checked`]): what is wrong with it, typed
//!   ([`crate::Wrong`]: what a match's checks say of any side, and what the
//!   rules hold a build to besides, their `build_check`), and its round set
//!   up, which the other questions are
//!   asked of: the folder's view ([`Checked::folder_view`]), the overview
//!   ([`Checked::overview`]) and the face its navi starts the round with
//!   ([`Checked::face`]).
//! - **The overview** ([`Overview`]): each number a round starts the navi
//!   with, as the navi alone has it and as the build's installed entries
//!   leave it (the NaviCust's programs, the patch cards), and those the
//!   game's rules give beyond them, by name; what gives the navi its
//!   abilities; its bugs, each by its name's key in the game's
//!   strings and its level; and the budgets of the build's lists (the patch
//!   cards' MB).
//! - **A chip, for a list** ([`ChipInfo`]): its family (whose icon the game
//!   shows as its element), class, MB, attack, codes and place in the
//!   library's order; rows of a chip in a code, sorted ([`sorted`]).
//!
//! This module names no game and no game's fact: the groups, the facts of
//! forms and the folder are the game's data; the numbers are the engine's
//! stats; a name is a key into the content's strings.

use crate::check::{self, Problem};
use crate::facts::{self, Stated};
use crate::folders::{self, View};
use crate::{Count, Folder, Match, Side, Wrong, ids};
use saito_battle::Battle;
use saito_battle::content::{ChipClass, ChipCode, ChipFamily, ChipFlags, Content, Element, PlayerFact};
use saito_battle::custom::FolderChip;
use saito_battle::custom::folder::FOLDER_SIZE;
use saito_battle::rules::Fact;
use saito_battle::setup::NaviStats;
use saito_content_api::{ChipHandle, Data, DataKey, EntryHandle, FieldType, FormHandle, NaviHandle, Registry, Value};
use std::collections::HashMap;
use std::sync::Arc;

/// A version of a game as a group the content declares (docs/design/versions.md
/// §2.2: EXE6's Gregar, EXE5's Team ProtoMan, EXE4's Red Sun): its id, by
/// which a screen words it (the game's strings' text table [`TEXT_TABLE`]
/// names it: [`Group::text_key`]), and the color a screen draws it in
/// (0xRRGGBB: the version's own, Red Sun's red and Blue Moon's blue). A
/// build is of none: what a group holds (the definitions whose own
/// `version` names it) is a ruleset's to read (`ruleset::Rulesets`), and a
/// new build starts from one ([`Builds::new_build`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub id: String,
    pub color: u32,
}

impl Group {
    /// The key of the group's name in the game's strings' text table
    /// [`TEXT_TABLE`].
    pub fn text_key(&self) -> String {
        format!("version.{}", self.id)
    }
}

/// A fact of forms a build chooses (the build editor's selector,
/// docs/design/versions.md §2.1): the fact, the forms it may name in the
/// battle's order (each group's in the groups' order: EXE6's Crosses
/// Gregar's then Falzar's, its Cybeasts likewise; EXE4's and EXE5's
/// twelve souls in the soul button's), how many it holds (as many as the
/// battle's own list: the Cross window's five, the soul button's twelve),
/// and whether it is one form a side always states (the side's version:
/// EXE6's Cybeast).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormChoice {
    pub fact: String,
    pub forms: Vec<FormHandle>,
    pub room: usize,
    pub one: bool,
}

/// The game's strings' text table that names what a build is made of: each
/// group, a version (`version.<id>`), and each preset of each choice
/// (`<choice>.<preset>`).
pub const TEXT_TABLE: &str = "builds";

/// One of a choice's presets: its id, by which a screen words it, the least
/// value of the choice's fact that is this preset's (the game's line, where
/// a number tells the presets apart), an optional version group id (EXE3's
/// Ground = white, Shadow = blue), and the facts it sets together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preset {
    pub id: String,
    from: Option<i64>,
    pub version: Option<String>,
    set: Data,
}

/// A choice a build makes beside its forms, of a few presets, each of
/// which sets its facts together (EXE4's and EXE5's light or dark MegaMan:
/// the light/dark value and the base HP): its id, by which a screen words
/// it, and its presets in the order a screen offers them, the first a new
/// build's unless paired choices use the setup defaults. A choice may be one navi's alone (`navi`): a build of another
/// navi has none of it, and its facts are the rules' defaults there. A build
/// is on a preset by the fact that tells them apart (`fact`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub presets: Vec<Preset>,
    navi: Option<NaviHandle>,
    fact: String,
    /// Optional condition hiding this choice when `fact` currently has any of `values`
    /// (e.g. EXE3's `style_element` is omitted when `style_type` is `"normal"`, and EXE2's
    /// when `style_type` is `"normal"` or `"hub"`).
    unless: Option<(String, Vec<String>)>,
    /// A paired selector with the same preset IDs. Picking its value exchanges the two.
    swap_with: Option<String>,
}

impl Choice {
    /// The preset named `id`.
    pub fn preset(&self, id: &str) -> Option<&Preset> {
        self.presets.iter().find(|p| p.id == id)
    }

    /// The key of the choice's own heading in the game's strings' text table
    /// [`TEXT_TABLE`].
    pub fn label_key(&self) -> &str {
        &self.id
    }

    /// The key of preset `preset`'s name in the game's strings' text table
    /// [`TEXT_TABLE`].
    pub fn text_key(&self, preset: &Preset) -> String {
        format!("{}.{}", self.id, preset.id)
    }

    /// The facts the choice's presets set, by name, each once.
    pub fn facts(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.presets.iter().flat_map(|p| fields(&p.set)).map(|(name, _)| name).collect();
        names.sort();
        names.dedup();
        names
    }
}

/// A preset a build was put on that changed it ([`Builds::settle`]): the
/// choice, the preset, and the value the choice's fact had (a number's: a
/// save's light/dark value of 100 is the dark preset's), for an import to
/// say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Taken {
    pub choice: String,
    pub preset: String,
    pub was: Option<i64>,
}

/// A list of a build whose entries go in slots (EXE4's patch cards: six
/// catalog slots, each shown under its label, a card belonging in one): the
/// setup field, and the slots' names by number, as the game shows them. An
/// entry's own slot is its definition's ([`Slots::own`]); a build keeps
/// each entry in its own (the rules' `build_check`: [`crate::Wrong::Slot`]),
/// so putting one in puts it there ([`Slots::put`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slots {
    pub field: String,
    pub names: Vec<String>,
    /// The fields of the list's records that hold the entry and its slot,
    /// and the field of an entry's data that says its own slot.
    entry: String,
    slot: String,
    own: String,
}

impl Slots {
    /// The slot `entry` belongs in (from 0), if its definition says one.
    pub fn own(&self, content: &Content, entry: EntryHandle) -> Option<usize> {
        let key = &content.defs.entry(entry).key;
        let own = content.defs.definitions.get(Registry::Entry, key)?.spec.field(&self.own).int()?;
        usize::try_from(own).ok()
    }

    /// The name the game shows slot `slot` under ("0A").
    pub fn name(&self, slot: usize) -> Option<&str> {
        self.names.get(slot).map(String::as_str)
    }

    /// The field of an entry's data that names a slot by its number (its own
    /// slot; in a table of its data, another slot it names: a two-part
    /// card's other half's).
    pub fn slot_field(&self) -> &str {
        &self.own
    }

    /// `side`'s list: each entry and the slot it is in, in the list's order.
    fn stated(&self, content: &Content, side: &Side) -> Vec<(EntryHandle, usize)> {
        let Some(Stated::List(items)) = side.facts.get(content, &self.field) else { return Vec::new() };
        let of = |record: &Stated| -> Option<(EntryHandle, usize)> {
            let Stated::Record(fields) = record else { return None };
            let get = |name: &str| fields.iter().find(|(k, _)| k == name).map(|(_, v)| v);
            match (get(&self.entry)?, get(&self.slot)?) {
                (Stated::Def(Registry::Entry, Some(h)), Stated::Number(n)) => Some((EntryHandle(*h), usize::try_from(*n).ok()?)),
                _ => None,
            }
        };
        items.iter().filter_map(of).collect()
    }

    /// What each of the slots holds in `side`'s build, by the slot's number
    /// (as many as the slots have names; an entry in a slot past them is in
    /// none of these, and the build's check says so).
    pub fn held(&self, content: &Content, side: &Side) -> Vec<Option<EntryHandle>> {
        let mut out = vec![None; self.names.len()];
        for (entry, slot) in self.stated(content, side) {
            if let Some(place) = out.get_mut(slot) {
                *place = Some(entry);
            }
        }
        out
    }

    fn state(&self, content: &Content, side: &mut Side, mut list: Vec<(EntryHandle, usize)>) -> Result<(), String> {
        list.sort_by_key(|&(_, slot)| slot);
        let records: Vec<Fact> = list
            .iter()
            .map(|&(entry, slot)| {
                Fact::Record(vec![(self.entry.as_str(), Fact::Value(Value::Def(Registry::Entry, entry.0))), (self.slot.as_str(), Fact::Value(Value::Int(slot as i64)))])
            })
            .collect();
        side.set_fact(content, &self.field, &records)
    }

    /// Put `entry` in `side`'s build: in its own slot, in place of what that
    /// slot held (and out of any other slot it sat in). The slot it went
    /// into. An error: its definition says no slot.
    pub fn put(&self, content: &Content, side: &mut Side, entry: EntryHandle) -> Result<usize, String> {
        let own = self.own(content, entry).ok_or_else(|| format!("{} says no slot it belongs in", content.defs.entry(entry).key))?;
        let mut list = self.stated(content, side);
        list.retain(|&(e, slot)| e != entry && slot != own);
        list.push((entry, own));
        self.state(content, side, list)?;
        Ok(own)
    }

    /// Empty slot `slot` of `side`'s build.
    pub fn clear(&self, content: &Content, side: &mut Side, slot: usize) -> Result<(), String> {
        let mut list = self.stated(content, side);
        list.retain(|&(_, s)| s != slot);
        self.state(content, side, list)
    }
}

/// What a game says of its builds (its rules/builds module's data).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Builds {
    game: String,
    /// The groups (the versions), in the order every list shows them.
    pub groups: Vec<Group>,
    /// A build's other choices, each of a few presets (none in a game
    /// without: EXE6).
    pub choices: Vec<Choice>,
    /// The build's list whose entries go in slots, in a game that has one
    /// (EXE4's patch cards).
    pub slots: Option<Slots>,
    at_defaults: Vec<String>,
    new_set: Data,
    /// The folder a new save of the game starts with.
    pub new_folder: Folder,
}

/// The module of a game's rules that holds its builds' data.
const MODULE: &str = "rules/builds";

/// A table's fields, by name (none of another kind of value).
fn fields(d: &Data) -> Vec<(&str, &Data)> {
    match d {
        Data::Map(entries) => entries.iter().filter_map(|(k, v)| if let DataKey::Str(k) = k { Some((k.as_str(), v)) } else { None }).collect(),
        _ => Vec::new(),
    }
}

/// The ids of `content`'s game's groups (its builds data's `groups`), in
/// order; none where it states none.
pub fn group_ids(content: &Content) -> Vec<String> {
    let module = format!("{}:{MODULE}", content.game());
    match saito_battle::behavior::content_module_data(content, &module) {
        Some(Ok(data)) => items(data.field("groups")).iter().filter_map(|g| g.field("id").str().map(str::to_string)).collect(),
        _ => Vec::new(),
    }
}

/// The forms a fact's value names, in order (none of a value of another
/// registry's definitions).
fn form_defs(value: &Stated) -> Vec<FormHandle> {
    match value {
        Stated::Def(Registry::Form, Some(h)) => vec![FormHandle(*h)],
        Stated::List(items) => items.iter().flat_map(form_defs).collect(),
        _ => Vec::new(),
    }
}

/// A list's items (none of another kind of value).
fn items(d: &Data) -> &[Data] {
    match d {
        Data::List(items) => items,
        _ => &[],
    }
}

/// `value` (a build's datum: a number, a flag, a variant's or a definition's
/// name, a list of definitions' names) as the facts to state of `field`.
fn facts_of<'v>(content: &Content, game: &str, field: &facts::Field, value: &'v Data) -> Result<Vec<Fact<'v>>, String> {
    let element = match field.ty {
        FieldType::List(e, _) | FieldType::Array(e, _) => e,
        ty => ty,
    };
    let one = |v: &'v Data| -> Result<Fact<'v>, String> {
        Ok(match (element, v) {
            (_, Data::Int(n)) => Fact::Value(Value::Int(*n)),
            (_, Data::Bool(b)) => Fact::Value(Value::Bool(*b)),
            (FieldType::Ref(registry, of), Data::Str(name)) => {
                let h = ids::handle_of(content, game, *registry, of.as_deref(), name).ok_or_else(|| format!("{}: {game} has no {registry} {name:?}", field.name))?;
                Fact::Value(Value::Def(*registry, h))
            }
            (_, Data::Str(name)) => Fact::Name(name),
            (_, other) => return Err(format!("{}: {other:?} is no value of a fact", field.name)),
        })
    };
    match value {
        Data::List(list) => list.iter().map(one).collect(),
        // (An empty Luau table reads as a table of no fields: an empty list.)
        Data::Map(m) if m.is_empty() => Ok(Vec::new()),
        v => Ok(vec![one(v)?]),
    }
}

/// State each fact of `set` (a table by the facts' names) of `side`.
fn state(content: &Content, game: &str, side: &mut Side, set: &Data) -> Result<(), String> {
    for (name, value) in fields(set) {
        let field = facts::field(content, name).ok_or_else(|| facts::no_field(content, name))?;
        side.set_fact(content, name, &facts_of(content, game, &field, value)?)?;
    }
    Ok(())
}

impl Builds {
    /// `game`'s builds, read from its rules/builds module as the content
    /// loaded it; an error names what the module lacks (or that the game
    /// has none).
    pub fn of(content: &Content, game: &str) -> Result<Builds, String> {
        crate::playable(content, game)?;
        let module = format!("{game}:{MODULE}");
        let data = saito_battle::behavior::content_module_data(content, &module).ok_or_else(|| format!("{game} says nothing of its builds (no module {MODULE})"))??;
        let groups: Vec<Group> = items(data.field("groups"))
            .iter()
            .map(|g| match (g.field("id"), g.field("color").int().and_then(|c| u32::try_from(c).ok()).filter(|c| *c <= 0xFF_FFFF)) {
                (Data::Str(id), Some(color)) => Ok(Group { id: id.clone(), color }),
                _ => Err(format!("{module}: a group has its `id` and its `color` (0xRRGGBB)")),
            })
            .collect::<Result<_, _>>()?;
        if data.field("groups") == &Data::Nil {
            return Err(format!("{module}: no `groups`"));
        }
        let mut choices: Vec<Choice> = Vec::new();
        for c in items(data.field("choices")) {
            let (Data::Str(id), Data::Str(fact)) = (c.field("id"), c.field("fact")) else { return Err(format!("{module}: a choice has its `id` and the `fact` that tells its presets apart")) };
            facts::field(content, fact).ok_or_else(|| format!("{module}: choice {id}: {}", facts::no_field(content, fact)))?;
            let navi = match c.field("navi") {
                Data::Nil => None,
                Data::Str(name) => Some(ids::navi(content, game, name).ok_or_else(|| format!("{module}: choice {id}: {game} has no navi {name:?}"))?),
                other => return Err(format!("{module}: choice {id}: its navi is a navi's name, not {other:?}")),
            };
            let unless = match c.field("unless") {
                Data::Nil => None,
                u => match (u.field("fact"), u.field("value"), u.field("values")) {
                    (Data::Str(f), Data::Str(v), Data::Nil) => {
                        facts::field(content, f).ok_or_else(|| format!("{module}: choice {id}: unless: {}", facts::no_field(content, f)))?;
                        Some((f.clone(), vec![v.clone()]))
                    }
                    (Data::Str(f), Data::Nil, Data::List(vs)) => {
                        facts::field(content, f).ok_or_else(|| format!("{module}: choice {id}: unless: {}", facts::no_field(content, f)))?;
                        let vals: Vec<String> = vs.iter().filter_map(|x| x.str().map(str::to_string)).collect();
                        if vals.is_empty() || vals.len() != vs.len() {
                            return Err(format!("{module}: choice {id}: `unless.values` must be a non-empty list of strings"));
                        }
                        Some((f.clone(), vals))
                    }
                    _ => return Err(format!("{module}: choice {id}: `unless` has its `fact` and `value` (or `values`)")),
                },
            };
            let presets: Vec<Preset> = items(c.field("presets"))
                .iter()
                .map(|p| match p.field("id") {
                    Data::Str(preset) => Ok(Preset {
                        id: preset.clone(),
                        from: p.field("from").int(),
                        version: p.field("version").str().map(str::to_string),
                        set: p.field("set").clone(),
                    }),
                    _ => Err(format!("{module}: choice {id}: a preset has its `id`")),
                })
                .collect::<Result<_, _>>()?;
            if presets.is_empty() {
                return Err(format!("{module}: choice {id} has no presets"));
            }
            let swap_with = c.field("swap_with").str().map(str::to_owned);
            choices.push(Choice { id: id.clone(), presets, navi, fact: fact.clone(), unless, swap_with });
        }
        let slots = match data.field("slots") {
            Data::Nil => None,
            s => {
                let text = |name: &str| match s.field(name) {
                    Data::Str(v) => Ok(v.clone()),
                    _ => Err(format!("{module}: `slots` has its `{name}`")),
                };
                let field = text("field")?;
                facts::field(content, &field).ok_or_else(|| format!("{module}: slots: {}", facts::no_field(content, &field)))?;
                let names: Vec<String> = items(s.field("names")).iter().filter_map(|n| if let Data::Str(n) = n { Some(n.clone()) } else { None }).collect();
                if names.is_empty() {
                    return Err(format!("{module}: `slots` names no slot"));
                }
                Some(Slots { field, names, entry: text("entry")?, slot: text("slot")?, own: text("own")? })
            }
        };
        let at_defaults = items(data.field("at_defaults")).iter().filter_map(|f| if let Data::Str(f) = f { Some(f.clone()) } else { None }).collect();
        let new = data.field("new");
        let mut new_folder = Folder::EMPTY;
        let stated = items(new.field("folder"));
        if stated.len() != FOLDER_SIZE {
            return Err(format!("{module}: a new save's folder has {} chips, not {FOLDER_SIZE}", stated.len()));
        }
        for (slot, e) in new_folder.chips.iter_mut().zip(stated) {
            let (Data::Str(chip), Data::Str(code)) = (e.field("chip"), e.field("code")) else { return Err(format!("{module}: a folder's entry is a chip and its code")) };
            let id = ids::chip(content, game, chip).ok_or_else(|| format!("{module}: {game} has no chip {chip:?}"))?;
            let code = code.chars().next().and_then(ChipCode::from_letter).ok_or_else(|| format!("{module}: {code:?} is no chip code"))?;
            *slot = Some(FolderChip::new(id, code));
        }
        Ok(Builds { game: game.to_string(), groups, choices, slots, at_defaults, new_set: new.field("set").clone(), new_folder })
    }

    /// The game these are the builds of.
    pub fn game(&self) -> &str {
        &self.game
    }

    /// The group named `id`.
    pub fn group(&self, id: &str) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    /// The place of the group of form `f`'s own version among the groups
    /// (past them: of none), which the battle's order of a fact's forms goes
    /// by.
    fn group_place(&self, content: &Content, f: FormHandle) -> usize {
        let version = content.defs.forms.get(f.index()).and_then(|d| d.record.version.as_deref());
        version.and_then(|v| self.groups.iter().position(|g| g.id == v)).unwrap_or(usize::MAX)
    }

    /// The facts of forms `side`'s build chooses, the side's version (one
    /// form, EXE6's Cybeast) first: each fact with the forms it may name in
    /// the battle's order, both versions' ([`FormChoice`]). A list of forms
    /// is its navi's that changes form alone (EXE6's Crosses, the souls): a
    /// build of another navi has none of it.
    pub fn form_choices(&self, content: &Content, side: &Side) -> Vec<FormChoice> {
        let changes_form = content.navi(side.navi(content)).forms.is_some();
        facts::form_facts(content)
            .into_iter()
            .filter_map(|f| {
                let one = facts::is_version_form(content, &f);
                if !one && !changes_form {
                    return None;
                }
                let mut forms = facts::offered_forms(content, &f)?;
                forms.sort_by_key(|&h| self.group_place(content, h));
                let room = match f.ty {
                    FieldType::Array(_, n) => *n as usize,
                    FieldType::List(_, n) => *n as usize,
                    _ => 1,
                };
                Some(FormChoice { fact: f.name.to_string(), forms, room, one })
            })
            .collect()
    }

    /// The forms `side` states of fact `fact` of forms, in order.
    pub fn chosen_forms(&self, content: &Content, side: &Side, fact: &str) -> Vec<FormHandle> {
        side.facts.get(content, fact).map(|v| form_defs(&v)).unwrap_or_default()
    }

    /// Choose form `form` for `side`'s fact `fact` of forms
    /// ([`Builds::form_choices`]): the one form of a fact of one (the
    /// Cybeast); in a list, taken out where it is in, else put in where
    /// the list has room, in the battle's order. Whether it changed.
    pub fn choose_form(&self, content: &Content, side: &mut Side, fact: &str, form: FormHandle) -> bool {
        let Some(choice) = self.form_choices(content, side).into_iter().find(|c| c.fact == fact) else { return false };
        if !choice.forms.contains(&form) {
            return false;
        }
        let mut chosen = self.chosen_forms(content, side, fact);
        if choice.one {
            if chosen == [form] {
                return false;
            }
            chosen = vec![form];
        } else if let Some(at) = chosen.iter().position(|&f| f == form) {
            chosen.remove(at);
        } else if chosen.len() < choice.room {
            chosen.push(form);
            chosen.sort_by_key(|f| choice.forms.iter().position(|x| x == f).unwrap_or(usize::MAX));
        } else {
            return false;
        }
        let values: Vec<Fact> = chosen.iter().map(|f| Fact::Value(Value::Def(Registry::Form, f.0))).collect();
        side.set_fact(content, fact, &values).is_ok()
    }

    /// Put forms `forms` of `side`'s list `fact` of forms all in (`on`), or
    /// take them all out (the Navi tab's ALL and NONE, of a version's group
    /// or of the whole list): in, in the order given where the list has
    /// room, kept in the battle's order. Whether it changed, and how many of
    /// them were left out for want of room. A fact of one form (the Cybeast)
    /// is no list: nothing.
    pub fn choose_forms(&self, content: &Content, side: &mut Side, fact: &str, forms: &[FormHandle], on: bool) -> (bool, usize) {
        let Some(choice) = self.form_choices(content, side).into_iter().find(|c| c.fact == fact && !c.one) else { return (false, 0) };
        let before = self.chosen_forms(content, side, fact);
        let mut chosen = before.clone();
        let mut left = 0;
        for &f in forms.iter().filter(|f| choice.forms.contains(f)) {
            let at = chosen.iter().position(|&c| c == f);
            match (on, at) {
                (true, None) if chosen.len() < choice.room => chosen.push(f),
                (true, None) => left += 1,
                (false, Some(at)) => {
                    chosen.remove(at);
                }
                _ => {}
            }
        }
        chosen.sort_by_key(|f| choice.forms.iter().position(|x| x == f).unwrap_or(usize::MAX));
        if chosen == before {
            return (false, left);
        }
        let values: Vec<Fact> = chosen.iter().map(|f| Fact::Value(Value::Def(Registry::Form, f.0))).collect();
        (side.set_fact(content, fact, &values).is_ok(), left)
    }

    /// Set `side`'s version and forms to group `group`: each fact of forms it chooses
    /// ([`Builds::form_choices`]) the forms it offers of the group's version
    /// (EXE6's version's Cybeast and five Crosses, EXE4's and EXE5's six
    /// souls of it). What a new build starts from. An error: no such group.
    pub fn take_group(&self, content: &Content, side: &mut Side, group: &str) -> Result<(), String> {
        if self.groups.is_empty() && group.is_empty() {
            return Ok(());
        }
        if self.group(group).is_none() {
            let known: Vec<&str> = self.groups.iter().map(|g| g.id.as_str()).collect();
            return Err(format!("{} has no version {group:?} (its are {})", self.game, known.join(", ")));
        }
        let mut made = side.clone();
        // Named versions (EXE3) have no form choice to set below.
        if let Some(field) = content.defs.fact_name(PlayerFact::Version)
            && let Some(version @ Fact::Name(_)) = facts::version_fact(content, group)
        {
            made.set_fact(content, field, &[version])?;
        }
        for choice in self.form_choices(content, side) {
            let own: Vec<Fact> = choice
                .forms
                .iter()
                .filter(|&&f| content.defs.forms.get(f.index()).and_then(|d| d.record.version.as_deref()) == Some(group))
                .take(choice.room)
                .map(|f| Fact::Value(Value::Def(Registry::Form, f.0)))
                .collect();
            made.set_fact(content, &choice.fact, &own)?;
        }
        *side = made;
        Ok(())
    }

    /// The choice named `id`.
    pub fn choice(&self, id: &str) -> Option<&Choice> {
        self.choices.iter().find(|c| c.id == id)
    }

    /// Version-exclusive choice presets: `(fact_name, variant_name, version_id)` for every
    /// choice preset that declares a `version` (e.g. EXE3's Ground = `"white"`, Shadow = `"blue"`).
    pub fn version_variants(&self) -> Vec<(String, String, String)> {
        let mut out = Vec::new();
        for c in &self.choices {
            for p in &c.presets {
                let Some(version) = &p.version else { continue };
                let variant = p.set.field(&c.fact).str().unwrap_or(&p.id);
                out.push((c.fact.clone(), variant.to_string(), version.clone()));
            }
        }
        out
    }

    /// Whether `side` has choice `c`: any navi's, or its own navi's, and not
    /// hidden by its `unless` condition.
    fn offers(&self, content: &Content, side: &Side, c: &Choice) -> bool {
        if !c.navi.is_none_or(|n| side.stated_navi(content) == Some(n)) {
            return false;
        }
        if let Some((fact, values)) = &c.unless
            && matches!(side.facts.get(content, fact), Some(Stated::Variant(Some(v))) if values.iter().any(|x| x == &v))
        {
            return false;
        }
        true
    }

    /// The choices `side` has, in the game's order: a choice of one navi
    /// alone is none of another navi's build (EXE5's light or dark is
    /// MegaMan's: a team navi's build has no such choice).
    pub fn choices_of(&self, content: &Content, side: &Side) -> Vec<&Choice> {
        self.choices.iter().filter(|c| self.offers(content, side, c)).collect()
    }

    /// The preset of choice `choice` that `side` is on: where a number tells
    /// the presets apart, the one with the highest line the side's value
    /// reaches (EXE5's light/dark value: 470 or more is light's, under it
    /// dark's); else the first whose facts are all the side's; else the
    /// first. None: the game has no such choice, or the side's navi none of
    /// it.
    pub fn preset_of(&self, content: &Content, side: &Side, choice: &str) -> Option<&Preset> {
        let c = self.choice(choice).filter(|c| self.offers(content, side, c))?;
        let on_the_line = match side.facts.get(content, &c.fact) {
            Some(Stated::Number(n) | Stated::Optional(Some(n))) => c.presets.iter().filter(|p| p.from.is_some_and(|from| from <= n)).max_by_key(|p| p.from),
            _ => None,
        };
        let exactly = || c.presets.iter().find(|p| self.sets(content, side, &p.set));
        on_the_line.or_else(exactly).or(c.presets.first())
    }

    /// Whether every fact of `set` is `side`'s already.
    fn sets(&self, content: &Content, side: &Side, set: &Data) -> bool {
        let mut as_it = side.clone();
        state(content, &self.game, &mut as_it, set).is_ok() && as_it.facts == side.facts
    }

    /// The legal customizable base HP range `(min, max)` for `side`, if the game
    /// exposes base HP editing for `side`'s navi (EXE4 and EXE5 MegaMan: 1..=1000
    /// for Light, 1..=997 for Dark since reaching Dark requires at least 3 dark
    /// chip uses; None for EXE5 team navis and EXE6).
    pub fn base_hp_range(&self, content: &Content, side: &Side) -> Option<(u16, u16)> {
        let hp_fact = content.defs.fact_name(PlayerFact::BaseHp)?;
        let choice = self.choices_of(content, side).into_iter().find(|c| c.facts().contains(&hp_fact))?;
        let preset_max = self
            .preset_of(content, side, &choice.id)
            .and_then(|p| p.set.field(hp_fact).int())
            .filter(|n| (1..=u16::MAX as i64).contains(n))
            .map(|n| n as u16);
        let max = preset_max.unwrap_or_else(|| match facts::Facts::defaults(content).get(content, hp_fact) {
            Some(Stated::Number(n) | Stated::Optional(Some(n))) if (1..=u16::MAX as i64).contains(&n) => n as u16,
            _ => 1000,
        });
        Some((1, max))
    }

    /// `side`'s current base HP, when [`Builds::base_hp_range`] is `Some`.
    pub fn base_hp(&self, content: &Content, side: &Side) -> Option<u16> {
        let (_, max) = self.base_hp_range(content, side)?;
        let hp_fact = content.defs.fact_name(PlayerFact::BaseHp)?;
        match side.facts.get(content, hp_fact) {
            Some(Stated::Number(n) | Stated::Optional(Some(n))) => Some(n.clamp(0, u16::MAX as i64) as u16),
            _ => Some(max),
        }
    }

    /// Set `side`'s base HP within [`Builds::base_hp_range`].
    pub fn set_base_hp(&self, content: &Content, side: &mut Side, hp: u16) -> Result<(), String> {
        let Some((min, max)) = self.base_hp_range(content, side) else {
            return Err(format!("{} does not allow custom base HP for this navi", self.game));
        };
        if hp < min || hp > max {
            return Err(format!("base HP {hp} is out of range ({min}..={max})"));
        }
        let hp_fact = content.defs.fact_name(PlayerFact::BaseHp).ok_or_else(|| "no base HP fact".to_string())?;
        side.set_fact(content, hp_fact, &[Fact::Value(Value::Int(hp as i64))])
    }

    /// Whether `hp` matches the default base HP of any preset in `c`.
    fn is_preset_base_hp(c: &Choice, hp_fact: &str, hp: i64) -> bool {
        c.presets.iter().any(|p| p.set.field(hp_fact).int() == Some(hp))
    }

    /// Put `side` on preset `preset` of choice `choice`: its facts, set
    /// together. If the user has already customized base HP away from the
    /// choice's preset defaults, switching presets preserves that custom base HP
    /// (clamped to the target preset's legal upper bound, e.g. 997 for Dark).
    pub fn take_preset(&self, content: &Content, side: &mut Side, choice: &str, preset: &str) -> Result<(), String> {
        let c = self.choice(choice).ok_or_else(|| format!("{} has no choice {choice:?}", self.game))?;
        if !self.offers(content, side, c) {
            return Err(format!("{choice} is no choice of the side's navi"));
        }
        let p = c.preset(preset).ok_or_else(|| {
            let known: Vec<&str> = c.presets.iter().map(|p| p.id.as_str()).collect();
            format!("{choice} has no preset {preset:?} (its are {})", known.join(", "))
        })?;
        let preserved_hp = self.base_hp_range(content, side).and_then(|(min, _)| {
            let hp_fact = content.defs.fact_name(PlayerFact::BaseHp)?;
            if !c.facts().contains(&hp_fact) {
                return None;
            }
            let cur = match side.facts.get(content, hp_fact) {
                Some(Stated::Number(n) | Stated::Optional(Some(n))) => n,
                _ => return None,
            };
            let target_max = p.set.field(hp_fact).int().unwrap_or(1000);
            if cur >= min as i64 && !Self::is_preset_base_hp(c, hp_fact, cur) {
                Some((hp_fact, cur.min(target_max)))
            } else {
                None
            }
        });
        let mut made = side.clone();
        if let Some(peer) = &c.swap_with
            && self.preset_of(content, side, peer).is_some_and(|other| other.id == preset)
        {
            let old = self.preset_of(content, side, choice).unwrap();
            let replacement = self.choice(peer).and_then(|other| other.preset(&old.id)).ok_or_else(|| format!("{peer} has no preset {:?}", old.id))?;
            state(content, &self.game, &mut made, &replacement.set)?;
        }
        state(content, &self.game, &mut made, &p.set)?;
        if let Some((hp_fact, cur)) = preserved_hp {
            made.set_fact(content, hp_fact, &[Fact::Value(Value::Int(cur))])?;
        }
        self.settle(content, &mut made);
        *side = made;
        Ok(())
    }

    /// Settle `side`'s choices, as a build read from a file or made from a
    /// save is settled: each choice it has, on the preset it is on
    /// ([`Builds::preset_of`]: a value that is neither preset's takes the
    /// one on its side of the game's line), with every fact that preset
    /// sets — while preserving a valid custom base HP (`1..=preset_max`, e.g.
    /// 1..=1000 for Light and 1..=997 for Dark) if `side` already states one;
    /// and each choice its navi has none of, with its facts back at the rules'
    /// defaults. The presets that changed the side, for an import to say which
    /// it took.
    pub fn settle(&self, content: &Content, side: &mut Side) -> Vec<Taken> {
        let mut taken = Vec::new();
        for c in &self.choices {
            if !self.offers(content, side, c) {
                for name in c.facts() {
                    side.facts.reset(content, name);
                }
                continue;
            }
            let Some(p) = self.preset_of(content, side, &c.id) else { continue };
            let was = match side.facts.get(content, &c.fact) {
                Some(Stated::Number(n) | Stated::Optional(Some(n))) => Some(n),
                _ => None,
            };
            let preserved_hp = self.base_hp_range(content, side).and_then(|(min, max)| {
                let hp_fact = content.defs.fact_name(PlayerFact::BaseHp)?;
                if !c.facts().contains(&hp_fact) {
                    return None;
                }
                let cur = match side.facts.get(content, hp_fact) {
                    Some(Stated::Number(n) | Stated::Optional(Some(n))) => n,
                    _ => return None,
                };
                if cur >= min as i64 && cur <= max as i64 { Some((hp_fact, cur)) } else { None }
            });
            let before = side.facts.clone();
            let mut made = side.clone();
            if state(content, &self.game, &mut made, &p.set).is_ok() {
                if let Some((hp_fact, cur)) = preserved_hp {
                    let _ = made.set_fact(content, hp_fact, &[Fact::Value(Value::Int(cur))]);
                }
                if made.facts != before {
                    *side = made;
                    taken.push(Taken { choice: c.id.clone(), preset: p.id.clone(), was });
                }
            }
        }
        taken
    }

    /// Whether fact `name` is one no build states: always the rules'
    /// default (the game's `at_defaults`, and the facts of the engine's
    /// level and base HP roles; every build plays at the most its game
    /// allows). A fact a choice's presets set is stated by them (EXE5's
    /// base HP, with its light or dark MegaMan).
    pub fn never_stated(&self, content: &Content, name: &str) -> bool {
        let by_a_choice = self.choices.iter().any(|c| c.facts().contains(&name));
        !by_a_choice && (self.at_defaults.iter().any(|f| f == name) || matches!(facts::role_of(content, name), Some(PlayerFact::Level | PlayerFact::BaseHp)))
    }

    /// Set `side` to what every build is: the facts no build states back at
    /// the rules' defaults, a navi that must have a level at its last, and
    /// its choices settled ([`Builds::settle`]: an import that says which
    /// presets it took settles first, and reads them). The facts that
    /// changed, by name (a save's import says them).
    pub fn as_built(&self, content: &Content, side: &mut Side) -> Vec<String> {
        let before = side.clone();
        for f in facts::fields(content) {
            if self.never_stated(content, f.name) {
                side.facts.reset(content, f.name);
            }
        }
        if let Some(navi) = side.stated_navi(content)
            && content.defs.fact_name(PlayerFact::Level).is_some()
        {
            let _ = side.set_level(content, crate::play_level(content, navi));
        }
        self.settle(content, side);
        facts::fields(content).into_iter().filter(|f| before.facts.get(content, f.name) != side.facts.get(content, f.name)).map(|f| f.name.to_string()).collect()
    }

    /// Make `side` a build of navi `navi`, as a build is: its level at its
    /// last, its form list none for a navi that doesn't change form (and, for
    /// one that does, the list it holds, else its own of the side's version:
    /// EXE6's Cybeast's five Crosses), and its choices settled (one that isn't
    /// this navi's back at the rules' defaults: a team navi is neither light
    /// nor dark, and its HP its story's). What the side has installed stays
    /// as it is.
    pub fn set_navi(&self, content: &Content, side: &mut Side, navi: NaviHandle) -> Result<(), String> {
        let mut made = side.clone();
        made.set_navi(content, navi)?;
        if content.navi(navi).forms.is_none() || made.facts.form_list(content).is_empty() {
            made.state_own_forms(content);
        }
        self.as_built(content, &mut made);
        *side = made;
        Ok(())
    }

    /// A new build from group `group`: the game's navi that changes form
    /// (MegaMan), the forms its facts offer of the group's version
    /// ([`Builds::take_group`]: EXE6's Cybeast and Crosses, EXE4's and
    /// EXE5's souls), the folder a new save of the game starts with (no
    /// Regular or tag chip, as a new save's), the first preset of each of
    /// its unpaired choices (a light MegaMan), what the game says a new build states
    /// besides, and every other fact the rules' default (an empty NaviCust
    /// on the largest board, no patch cards). It keeps its game's rules
    /// ([`Checked::of`] finds nothing wrong with it).
    pub fn new_build(&self, content: &Content, group: &str) -> Result<Side, String> {
        let mut side = Side::fresh(content, &self.game)?;
        state(content, &self.game, &mut side, &self.new_set)?;
        self.take_group(content, &mut side, group)?;
        for c in self.choices_of(content, &side) {
            // Paired choices share display order but have distinct setup defaults.
            if c.swap_with.is_none() {
                state(content, &self.game, &mut side, &c.presets[0].set)?;
            }
        }
        side.set_folder(content, &self.new_folder)?;
        self.as_built(content, &mut side);
        Ok(side)
    }
}

/// A build checked: what is wrong with it, and its round set up for the
/// checks (the side on both sides of a match of its game; `check::set_up`:
/// no folder dealt, so a folder being made is set up as it is), which the
/// folder's view and the overview are asked of. Made again after each edit. A build is held to
/// more than a match's side is: what a match's checks say of any side
/// (`check::problems`: the facts, the rules' `validate`), and what the rules
/// hold a player's build to besides (their `build_check`: what the game
/// would run and no save made by play holds). A netplay offer is a build:
/// it is checked so too.
#[derive(Clone)]
pub struct Checked {
    preview: Option<Box<(Side, Overview)>>,
    face: std::sync::OnceLock<Option<Face>>,
    battle_preview: std::sync::OnceLock<Option<BattlePreview>>,
    game: String,
    /// What is wrong with the build, typed; empty: it can be played.
    pub problems: Vec<Problem>,
    battle: Option<Battle>,
    limits: crate::ruleset::Limits,
    folder_exclusive: Vec<std::collections::BTreeSet<crate::ruleset::Item>>,
}

impl Checked {
    /// `side` checked as a build of `game`: every problem saito-match's
    /// checks and the game's rules find with it, of any side's and of a
    /// build's.
    pub fn of(content: &Arc<Content>, game: &str, side: &Side) -> Checked {
        let base = |problems, battle| Checked {
            preview: None,
            face: Default::default(),
            battle_preview: Default::default(),
            game: game.to_string(),
            problems,
            battle,
            limits: Default::default(),
            folder_exclusive: Vec::new(),
        };
        let none = |problems| base(problems, None);
        let m = match Match::empty(content, game) {
            Ok(m) => Match { sides: [side.clone(), side.clone()], ..m },
            Err(e) => return none(vec![Problem { side: None, field: None, entry: None, what: Wrong::Match, text: e }]),
        };
        let alone: Vec<Problem> = check::side_alone(content, game, side).into_iter().map(|p| Problem { side: Some(0), ..p }).collect();
        if !alone.is_empty() {
            return none(alone);
        }
        match check::set_up(content, &m) {
            Ok(mut b) => {
                let mut problems = check::validated(&mut b, 0);
                problems.extend(check::built(&mut b, 0));
                base(problems, Some(b))
            }
            Err(e) => none(vec![Problem { side: Some(0), field: None, entry: None, what: Wrong::Internal, text: e }]),
        }
    }

    /// `side` checked as a build of `game` under `ruleset`: [`Checked::of`]'s
    /// problems (adjusted for `ruleset.limits`), then one for each definition
    /// the build holds that the ruleset doesn't allow ([`crate::ruleset::Ruleset::problems`]).
    pub fn under(content: &Arc<Content>, game: &str, side: &Side, rulesets: &crate::ruleset::Rulesets, ruleset: &crate::ruleset::Ruleset) -> Checked {
        Checked::of(content, game, side).with_ruleset(content, side, rulesets, ruleset)
    }

    /// Apply a ruleset to a base check of this side without setting up a second battle.
    pub fn with_ruleset(self, content: &Arc<Content>, side: &Side, rulesets: &crate::ruleset::Rulesets, ruleset: &crate::ruleset::Ruleset) -> Checked {
        let mut checked = self;
        // Numeric limits and exclusivity can change the overview's budgets.
        if !ruleset.limits.is_empty() || !ruleset.exclusive("folder").is_empty() {
            checked.preview = None;
        }
        checked.limits = ruleset.limits.clone();
        checked.folder_exclusive = ruleset.exclusive("folder").to_vec();
        if !ruleset.limits.is_empty() {
            checked.apply_limits(content, side);
        }
        checked.problems.extend(ruleset.problems(rulesets, content, side));
        checked
    }

    fn apply_limits(&mut self, content: &Arc<Content>, side: &Side) {
        use saito_battle::content::{ChipClass, ChipFlags};
        let limits = self.limits.clone();
        let game = self.game.clone();
        let folder = side.folder(content);
        let caps = crate::capabilities::for_game(&game);
        let dark_total_override = limits.dark_total.filter(|_| caps.dark_chip_limits);
        let reg_override = limits.regular_mb.filter(|_| caps.regular_mb_limit);
        let tag_override = limits.tag_mb.filter(|_| caps.tag_mb_limit);
        // Filter out base-game problems whose limits are overridden by the ruleset.
        self.problems.retain(|p| match (&p.field, &p.what) {
            (Some(f), Wrong::Copies { chip, .. }) if f == "folder" => limits.effective_copies(&game, content, *chip).is_none(),
            (Some(f), Wrong::Class { class: ChipClass::Mega, .. }) if f == "folder" => limits.mega_total.is_none(),
            (Some(f), Wrong::Class { class: ChipClass::Giga, .. }) if f == "folder" => limits.giga_total.is_none(),
            (Some(f), Wrong::Dark(_)) if f == "folder" => dark_total_override.is_none(),
            (Some(f), Wrong::RegularMemory { .. }) if f == "folder" => reg_override.is_none(),
            (Some(f), Wrong::TagMemory(_)) if f == "folder" => tag_override.is_none(),
            (Some(f), Wrong::Budget(_)) if f == crate::facts::PATCH_CARDS => limits.patch_card_mb.is_none(),
            _ => true,
        });
        if limits.has_copy_overrides(&game) {
            let mut counts: std::collections::HashMap<ChipHandle, u32> = std::collections::HashMap::new();
            for fc in folder.chips() {
                *counts.entry(fc.id).or_default() += 1;
            }
            for (&chip, &used) in &counts {
                if let Some(limit) = limits.effective_copies(&game, content, chip)
                    && used > limit
                {
                    self.problems.push(Problem {
                        side: Some(0),
                        field: Some("folder".into()),
                        entry: None,
                        what: Wrong::Copies { chip, count: Count { used, limit } },
                        text: format!("folder holds {used} copies of {}, limit {limit}", content.defs.chip(chip).key),
                    });
                }
            }
        }
        if let Some(limit) = limits.mega_total {
            let used = folder
                .chips()
                .filter(|fc| {
                    let r = content.chip(fc.id);
                    r.class == ChipClass::Mega && !r.flags.has(ChipFlags::DARK)
                })
                .count() as u32;
            if used > limit {
                self.problems.push(Problem {
                    side: Some(0),
                    field: Some("folder".into()),
                    entry: None,
                    what: Wrong::Class { class: ChipClass::Mega, count: Count { used, limit } },
                    text: format!("folder holds {used} Mega chips, limit {limit}"),
                });
            }
        }
        if let Some(limit) = limits.giga_total {
            let used = folder
                .chips()
                .filter(|fc| {
                    let r = content.chip(fc.id);
                    r.class == ChipClass::Giga && !r.flags.has(ChipFlags::DARK)
                })
                .count() as u32;
            if used > limit {
                self.problems.push(Problem {
                    side: Some(0),
                    field: Some("folder".into()),
                    entry: None,
                    what: Wrong::Class { class: ChipClass::Giga, count: Count { used, limit } },
                    text: format!("folder holds {used} Giga chips, limit {limit}"),
                });
            }
        }
        if let Some(limit) = dark_total_override {
            let used = folder
                .chips()
                .filter(|fc| content.chip(fc.id).flags.has(ChipFlags::DARK))
                .count() as u32;
            if used > limit {
                self.problems.push(Problem {
                    side: Some(0),
                    field: Some("folder".into()),
                    entry: None,
                    what: Wrong::Dark(Count { used, limit }),
                    text: format!("folder holds {used} dark chips, limit {limit}"),
                });
            }
        }
        folders::push_mark_limit_problems(content, &game, &folder, &limits, &mut self.problems);
        if let Some(limit) = limits.patch_card_mb
            && caps.patch_card_mb_limit
            && let Some(overview) = self.overview(content, side)
            && let Some(list) = overview.lists.iter().find(|l| l.field == crate::facts::PATCH_CARDS)
            && list.count.used > limit
        {
            self.problems.push(Problem {
                side: Some(0),
                field: Some(crate::facts::PATCH_CARDS.into()),
                entry: None,
                what: Wrong::Budget(Count { used: list.count.used, limit }),
                text: format!("the patch cards are {} MB, past {limit}", list.count.used),
            });
        }
        if let Some(limit) = limits.star_total
            && crate::capabilities::for_game(&game).star_code_limit
        {
            let used = folder
                .chips()
                .filter(|fc| fc.code == saito_battle::content::ChipCode::ASTERISK)
                .count() as u32;
            if used > limit {
                self.problems.push(Problem {
                    side: Some(0),
                    field: Some("folder".into()),
                    entry: None,
                    what: Wrong::StarCodes(Count { used, limit }),
                    text: format!("folder holds {used} *-code chips, limit {limit}"),
                });
            }
        }
    }

    /// Whether the build can be played.
    pub fn ready(&self) -> bool {
        self.problems.is_empty()
    }

    /// The stats the build's round starts its navi with (none: the round
    /// doesn't start).
    pub fn stats(&self) -> Option<&NaviStats> {
        self.battle.as_ref().map(|b| &b.stats[0])
    }

    /// The stats each member of the build's party starts its round with,
    /// in order: its own navi first (as [`Checked::stats`]), then the
    /// partners its rules let join (EXE5's party battle). Empty: the round
    /// doesn't start.
    pub fn members(&self) -> &[NaviStats] {
        self.battle.as_ref().map_or(&[], |b| b.party[0].members())
    }

    /// The folder rules' view of `folder` on the build's limits
    /// ([`View::of`]): asked once for a folder as it stands, then read for
    /// every row of a list: the game's rules' alone (a chip a ruleset
    /// doesn't allow goes in, and is the build's problem under it:
    /// [`Checked::under`]). None: the round doesn't start.
    pub fn folder_view(&mut self, content: &Content, folder: &Folder) -> Option<View> {
        let mut view = View::of(content, &self.game, self.battle.as_mut()?, 0, folder)?;
        view.apply_limits(content, &self.game, folder, &self.limits);
        view.apply_exclusive(folder, &self.folder_exclusive);
        Some(view)
    }

    /// What the rules say of `folder`'s Regular and tag chips
    /// ([`folders::mark_problems`]): a folder editor asks it of the folder
    /// with a mark as it would be.
    pub fn mark_problems(&mut self, folder: &Folder) -> Vec<Problem> {
        let Some(b) = self.battle.as_mut() else { return Vec::new() };
        let content = b.content.clone();
        let mut out = folders::mark_problems(b, 0, folder);
        folders::apply_mark_limits(&content, &self.game, folder, &self.limits, &mut out);
        out
    }

    /// What the content gave each side for the round (including setup-resolved
    /// chip damages such as SP navis and EXE4's RedSun / BlueMoon). None: the
    /// round doesn't start.
    pub fn given(&self) -> Option<&saito_battle::given::Given> {
        self.battle.as_ref().map(|b| &b.given)
    }

    /// The face the build's navi starts its round with (the round's first
    /// tick puts the navi on the field, whose start sets its mood: a dark
    /// MegaMan's is his dark face). None: the round doesn't start, or no
    /// navi is on the field by then.
    pub fn face(&self) -> Option<Face> {
        self.face.get_or_init(|| self.starting_face()).clone()
    }

    fn starting_face(&self) -> Option<Face> {
        use saito_battle::kinds::player;
        let mut b = self.battle.clone()?;
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            b.tick(&Default::default(), Default::default());
            let p = b.player(0)?;
            let stats = &b.stats[0];
            if !b.content.navi(stats.navi).changes_form() {
                return Some(Face::Navi(stats.navi));
            }
            let form = b.content.form(stats.form);
            if form.mugshot.is_none() {
                let palette = b.objects.sprite(p).look.palette;
                return Some(Face::Sprite(form.sprite, form.idle_anim, palette));
            }
            let emotion = b.game_rules().emotion.name(player::emotion(&b, 0)).to_string();
            Some(Face::Form(stats.form, emotion, player::face_variant(&b, 0)))
        }))
        .ok()
        .flatten()
    }

    /// The starting battle idle sprite and any visible attached overlays for
    /// this build's navi (used by the Navi editor so every game displays the
    /// live battle sprite while build overviews keep their compact portrait).
    pub fn battle_preview(&self) -> Option<BattlePreview> {
        self.battle_preview.get_or_init(|| self.starting_battle_preview()).clone()
    }

    fn starting_battle_preview(&self) -> Option<BattlePreview> {
        use saito_battle::object::flags;
        let mut b = self.battle.clone()?;
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            // Tick twice so both the navi's init/put_on hook and any spawned
            // overlay object's own first update have initialized sprites & offsets.
            b.tick(&Default::default(), Default::default());
            b.tick(&Default::default(), Default::default());
            let p = b.player(0)?;
            let po = b.objects.get(p);
            let ps = b.objects.sprite(p);
            let body_sprite = ps.id?;
            let body = PreviewLayer {
                sprite: body_sprite,
                anim: ps.anim,
                palette: ps.look.palette,
                dx: 0,
                dy: 0,
                behind: false,
            };
            let mut overlays = Vec::new();
            for r in b.objects.in_order() {
                if r == p {
                    continue;
                }
                let o = b.objects.get(r);
                if o.alliance != po.alliance || !b.visible_to(r, 0) || o.flags & flags::NO_SPRITE_UPDATE != 0 {
                    continue;
                }
                let attached = po.related.contains(&Some(r))
                    || po.second_overlay == Some(r)
                    || o.related.contains(&Some(p));
                if !attached {
                    continue;
                }
                let s = b.objects.sprite(r);
                let Some(sprite) = s.id else { continue };
                if s.look.screen_space {
                    continue;
                }
                let dx = o.pos.x.wrapping_sub(po.pos.x) >> 16;
                let dy = (o.pos.y.wrapping_sub(po.pos.y) >> 16) - (o.pos.z.wrapping_sub(po.pos.z) >> 16);
                let behind = s.look.under_objects || o.pos.y < po.pos.y;
                overlays.push(PreviewLayer {
                    sprite,
                    anim: s.anim,
                    palette: s.look.palette,
                    dx,
                    dy,
                    behind,
                });
            }
            Some(BattlePreview { body, overlays })
        }))
        .ok()
        .flatten()
    }

    /// The build's overview. None: the round doesn't start.
    pub fn overview(&mut self, content: &Arc<Content>, side: &Side) -> Option<Overview> {
        if let Some((previous, value)) = self.preview.as_deref()
            && previous == side
        {
            return Some(value.clone());
        }
        let b = self.battle.as_mut()?;
        let with = b.stats[0];
        // The navi alone: the side with nothing installed.
        let alone = Match::empty(content, &self.game).ok().and_then(|m| {
            let bare = without_entries(content, side);
            check::set_up(content, &Match { sides: [bare.clone(), bare], ..m }).ok().map(|b| b.stats[0])
        });
        let alone = alone.unwrap_or(with);
        let stat = |of: fn(&NaviStats) -> i32| Stat { base: of(&alone), value: of(&with) };
        let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| b.overview(0))).ok().flatten().unwrap_or(Data::Nil);
        let entry = |d: &Data| match d.field("entry") {
            Data::Ref(Registry::Entry, key) => content.defs.entries.iter().position(|e| e.key == *key).map(|i| EntryHandle(i as u16)),
            _ => None,
        };
        let source = |d: &Data| {
            if let Data::Str(key) = d.field("name") {
                return Some(Source::Named(key.clone()));
            }
            let e = entry(d)?;
            Some(match d.field("effect").int() {
                Some(n) if n >= 1 => Source::Effect(e, n as usize - 1),
                _ => Source::Entry(e),
            })
        };
        let extent = |d: &Data| match (d.field("level").int(), d.field("amount").int()) {
            (Some(level), _) => Some(Extent::Level(level.clamp(0, 255) as u8)),
            (None, Some(amount)) => Some(Extent::Amount { amount: u32::try_from(amount).ok()?, of: d.field("of").int().and_then(|of| u32::try_from(of).ok()) }),
            (None, None) => None,
        };
        let bugs = items(answer.field("bugs"))
            .iter()
            .filter_map(|d| match (d.field("name"), extent(d)) {
                (Data::Str(key), Some(extent)) => Some(Bug::Named { key: key.clone(), extent }),
                _ => source(d).map(Bug::From),
            })
            .collect();
        let lists = items(answer.field("lists"))
            .iter()
            .filter_map(|d| {
                let (Data::Str(field), Data::Str(cost)) = (d.field("field"), d.field("cost")) else { return None };
                let mut count = Count { used: d.field("used").int()?.try_into().ok()?, limit: d.field("limit").int()?.try_into().ok()? };
                if field == crate::facts::PATCH_CARDS
                    && let Some(limit) = self.limits.patch_card_mb
                {
                    count.limit = limit;
                }
                // (A list's entry is the rules' place, from 1.)
                let entry = match d.field("entry").int() {
                    Some(n) => Some(usize::try_from(n).ok()?.checked_sub(1)?),
                    None => None,
                };
                Some(Budget { field: field.clone(), entry, cost: cost.clone(), count, once: matches!(d.field("once"), Data::Bool(true)) })
            })
            .collect();
        let tag_memory = self.folder_view(content, &side.folder(content)).and_then(|v| v.tag_memory);
        let attack_mult = answer.field("attack_mult").int().and_then(|n| i32::try_from(n).ok()).filter(|&n| n >= 1).unwrap_or(1);
        let value = Overview {
            hp: stat(|s| s.max_hp as i32),
            attack: Stat { base: alone.attack as i32 + 1, value: (with.attack as i32 + 1) * attack_mult },
            rapid: stat(|s| s.rapid as i32 + 1),
            charge: stat(|s| s.charge as i32 + 1),
            custom: stat(|s| s.custom_level as i32),
            mega: stat(|s| s.mega_level as i32),
            giga: stat(|s| s.giga_level as i32),
            regular_memory: stat(|s| s.reg_up as i32),
            stats: items(answer.field("stats")).iter().filter_map(named_stat).collect(),
            tag_memory,
            abilities: items(answer.field("abilities")).iter().filter_map(source).collect(),
            charge_shot: source(answer.field("charge_shot")),
            b_button: source(answer.field("b_button")),
            back_special: source(answer.field("back_special")),
            bugs,
            buster_charged: with.bugs.buster_charged,
            lists,
            switches: answer.field("switches").int().and_then(|n| u32::try_from(n).ok()),
            members: items(answer.field("members"))
                .iter()
                .filter_map(|m| {
                    let entry = usize::try_from(m.field("entry").int()?).ok()?;
                    Some((entry, items(m.field("stats")).iter().filter_map(named_stat).collect()))
                })
                .collect(),
        };
        self.preview = Some(Box::new((side.clone(), value.clone())));
        Some(value)
    }
}

/// A stat of the rules' own as an overview's answer gives it (`SetupStat`: its name, value and what the setup added).
fn named_stat(d: &Data) -> Option<NamedStat> {
    let Data::Str(key) = d.field("name") else { return None };
    let (value, added) = (i32::try_from(d.field("value").int()?).ok()?, i32::try_from(d.field("added").int()?).ok()?);
    Some(NamedStat { key: key.clone(), stat: Stat { base: value - added, value } })
}

/// The face the emotion window shows of a navi: its form's for an emotion
/// (by the emotion's name in the game's rules; of the form's second set
/// where the rules ask), a navi's own where it doesn't change form, or a
/// battle sprite frame `(sprite, anim, palette)` where the form has no
/// emotion-window mugshot (EXE3 Styles).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    Form(FormHandle, String, u8),
    Navi(NaviHandle),
    Sprite(saito_battle::content::SpriteId, u8, u8),
}

/// One sprite layer of a build's starting battle idle pose (body or attached
/// overlay), positioned relative to the navi's battle origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PreviewLayer {
    pub sprite: saito_battle::content::SpriteId,
    pub anim: u8,
    pub palette: u8,
    pub dx: i32,
    pub dy: i32,
    pub behind: bool,
}

/// A build's starting battle idle pose: its body sprite plus any visible
/// attached overlays (e.g. HubShade, Colonel's cape, KnightMan's ball,
/// GyroMan's propeller, NapalmMan's cannon, NumberMan's face, HeatMan's flame).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BattlePreview {
    pub body: PreviewLayer,
    pub overlays: Vec<PreviewLayer>,
}

/// `side` with nothing installed: each of its lists of entries of the game's
/// collections (the NaviCust's programs, the patch cards) empty. What its
/// round starts the navi with is the navi's own, before what the build
/// installs.
fn without_entries(content: &Content, side: &Side) -> Side {
    let holds_entries = |ty: &FieldType| match ty {
        FieldType::Ref(Registry::Entry, _) => true,
        FieldType::Record(fields) => fields.fields().iter().any(|f| matches!(f.ty, FieldType::Ref(Registry::Entry, _))),
        _ => false,
    };
    let mut bare = side.clone();
    for f in facts::fields(content) {
        if let FieldType::List(elem, _) | FieldType::Array(elem, _) = f.ty
            && holds_entries(elem)
        {
            let _ = bare.set_fact(content, f.name, &[]);
        } else if matches!(f.ty, FieldType::Ref(Registry::Entry, _)) {
            let _ = bare.set_fact(content, f.name, &[Fact::Value(Value::Nil)]);
        } else if f.name == "style_type" {
            let _ = bare.set_fact(content, f.name, &[Fact::Name("normal")]);
        } else if f.name == "style_element" {
            let _ = bare.set_fact(content, f.name, &[Fact::Name("null")]);
        }
    }
    bare
}

/// A number a round starts the navi with: as the navi alone has it (`base`),
/// and as the build leaves it (`value`), what its installed entries added
/// the difference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stat {
    pub base: i32,
    pub value: i32,
}

impl Stat {
    /// What the build's installed entries added (or took).
    pub fn added(self) -> i32 {
        self.value - self.base
    }
}

/// What gives a navi an ability or a bug, of the entries a build installs:
/// an entry of one of the game's collections (a NaviCust program at work: a
/// screen shows its name), one effect of an entry that lists its effects
/// (a patch card's line: its place in the entry's `effects`, from 0), or a
/// named passive ability from the game's strings' `abilities` table (e.g.
/// EXE1 Armor / EXE2-3 Style passives, `S-299`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Entry(EntryHandle),
    Effect(EntryHandle, usize),
    Named(String),
}

/// The strings' text table a named ability's key is of.
pub const ABILITIES_TABLE: &str = "abilities";

/// A stat the game's rules give of a build beyond the eight every game's
/// have, by its name's key in the game's strings' `stats` table (EXE5's
/// Soul Unison's turns: the NaviCust's and the patch cards' together, as
/// the battle gives them, and what they change them by).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedStat {
    pub key: String,
    pub stat: Stat,
}

/// The strings' text table a named stat's key is of.
pub const STATS_TABLE: &str = "stats";

/// A bug of a build's navi: by its name's key in the game's strings' `bugs`
/// table and how much of it there is, whoever brings it, the NaviCust or a
/// patch card; or as an installed entry's effect (a patch card's line: an
/// ordinary effect that the card marks as a drawback, which is no bug of its
/// own kind).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bug {
    Named { key: String, extent: Extent },
    From(Source),
}

/// How much of a named bug a build has: its level, or else its amount. The
/// game's rules say which (a game's rules/navicust, `card_bug`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extent {
    /// The bug's level: what the build's navi has is what the bug brings at
    /// that level. The NaviCust's bugs are at level 1 to 3; a patch card's
    /// is at the level whose work its own is (1, where the bug is only on or
    /// off); an HP drain's level is its own, 1 to 7, the NaviCust's and a
    /// card's together.
    Level(u8),
    /// The number a patch card's bug writes, where that is what no level of
    /// the bug brings: a number by itself (the damage as the custom screen
    /// opens), or one of `of` (the buster's blank shots of 16, the steps in
    /// 8 that leave a trail).
    Amount { amount: u32, of: Option<u32> },
}

/// The strings' text table a named bug's key is of.
pub const BUGS_TABLE: &str = "bugs";

/// A list of a build whose entries cost against a budget (the patch cards'
/// MB): the setup field, the field of an entry's data that is its cost,
/// what the list's entries cost together against the most they may, and
/// whether an entry goes into it once. With `entry`, the list is what the
/// field's element at that place (from 0) holds: a list of records each
/// with a list of its own (EXE5's party battle's partners, each with its
/// PartyCust programs against its gauge).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Budget {
    pub field: String,
    pub entry: Option<usize>,
    pub cost: String,
    pub count: Count,
    pub once: bool,
}

/// Why an entry can't go into a list of a build now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryRefusal {
    /// The list holds it, and holds an entry once.
    Installed,
    /// It costs `needs`, and the list has `free` left.
    Needs { needs: u32, free: u32 },
}

impl Budget {
    /// What `entry` costs (its data's cost field; none: it costs nothing).
    pub fn cost_of(&self, content: &Content, entry: EntryHandle) -> u32 {
        let key = &content.defs.entry(entry).key;
        let cost = content.defs.definitions.get(Registry::Entry, key).and_then(|d| d.spec.field(&self.cost).int());
        cost.and_then(|n| u32::try_from(n).ok()).unwrap_or(0)
    }

    /// Why `entry` can't go into `side`'s list now; none: it can.
    pub fn refusal(&self, content: &Content, side: &Side, entry: EntryHandle) -> Option<EntryRefusal> {
        let value = side.facts.get(content, &self.field);
        let value = match (self.entry, value) {
            (Some(at), Some(Stated::List(mut items))) => (at < items.len()).then(|| items.swap_remove(at)),
            (Some(_), _) => None,
            (None, value) => value,
        };
        let held = value.map(|v| named(&v)).unwrap_or_default();
        if self.once && held.contains(&entry.0) {
            return Some(EntryRefusal::Installed);
        }
        let (needs, free) = (self.cost_of(content, entry), self.count.free());
        (needs > free).then_some(EntryRefusal::Needs { needs, free })
    }
}

/// The entries a list's value names, at any depth.
fn named(value: &Stated) -> Vec<u16> {
    match value {
        Stated::Def(Registry::Entry, Some(h)) => vec![*h],
        Stated::List(items) => items.iter().flat_map(named).collect(),
        Stated::Record(fields) => fields.iter().flat_map(|(_, v)| named(v)).collect(),
        _ => Vec::new(),
    }
}

/// What a build comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Overview {
    /// The navi's HP.
    pub hp: Stat,
    /// The buster's attack, rapid and charge, as the games show them (1 to
    /// 5; the stats hold one less).
    pub attack: Stat,
    pub rapid: Stat,
    pub charge: Stat,
    /// The custom screen's chips.
    pub custom: Stat,
    /// The folder's Mega and Giga chip limits.
    pub mega: Stat,
    pub giga: Stat,
    /// The Regular memory, in MB.
    pub regular_memory: Stat,
    /// The stats the game's rules give beyond those eight, in their order.
    pub stats: Vec<NamedStat>,
    /// The tag memory, in MB, in a game whose folders have tag chips.
    pub tag_memory: Option<u32>,
    /// What gives the navi its abilities.
    pub abilities: Vec<Source>,
    /// The navi's compiled Charge Shot, B button override, and B+Back special (if any).
    pub charge_shot: Option<Source>,
    pub b_button: Option<Source>,
    pub back_special: Option<Source>,
    /// The navi's bugs, as the NaviCust and the patch cards together leave
    /// them: a bug that both bring is there once.
    pub bugs: Vec<Bug>,
    /// Buster slots (of 16) that fire a charged shot from the buster blank
    /// bug or a patch card (`NaviCustBugs::buster_charged`, EXE5/EXE6).
    pub buster_charged: u8,
    /// The budgets of the build's lists (the patch cards' MB; a party's
    /// partners' PartyCust gauges, each of its entry).
    pub lists: Vec<Budget>,
    /// The switches a round allows the side's party, where the rules limit
    /// them (`saito_battle::party::Party::switches` counts those made).
    pub switches: Option<u32>,
    /// The stats the game's rules give a member of the side's party beyond
    /// the engine's (EXE5's own chip's damage), by the member: 0 the build's
    /// navi, then its partners in order ([`Checked::members`]').
    pub members: Vec<(usize, Vec<NamedStat>)>,
}

impl Overview {
    /// The budget of the build's list `field`, if it has one.
    pub fn budget(&self, field: &str) -> Option<&Budget> {
        self.lists.iter().find(|b| b.field == field && b.entry.is_none())
    }

    /// The budget of the list held at entry `entry` (from 0) of the build's
    /// field `field`, if it has one (a party's partner's programs).
    pub fn budget_of(&self, field: &str, entry: usize) -> Option<&Budget> {
        self.lists.iter().find(|b| b.field == field && b.entry == Some(entry))
    }
}

/// A mark of a folder's entry: its Regular chip, or one of its two tag
/// chips, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    Regular,
    Tag1,
    Tag2,
}

/// The mark of `folder`'s entry `entry`, if it has one.
pub fn mark(folder: &Folder, entry: usize) -> Option<Mark> {
    if folder.regular.is_some_and(|r| r as usize == entry) {
        return Some(Mark::Regular);
    }
    match folder.tags {
        Some((a, _)) if a as usize == entry => Some(Mark::Tag1),
        Some((_, b)) if b as usize == entry => Some(Mark::Tag2),
        _ => None,
    }
}

/// How a chip's attack power is presented outside battle (a folder/library
/// list, detail strip, or attack sort).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ChipAttack {
    /// No attack power shown.
    None,
    /// Varies dynamically during battle (`???`).
    Variable,
    /// A fixed or setup-resolved numeric value (fixed chips, SP navis at
    /// their fastest deletion time, etc.).
    Fixed(u16),
}

impl ChipAttack {
    /// Display text for a chip's attack power: digits for [`ChipAttack::Fixed`],
    /// `"???"` for [`ChipAttack::Variable`], or `None` for [`ChipAttack::None`].
    pub fn display(self) -> Option<String> {
        match self {
            ChipAttack::None => None,
            ChipAttack::Variable => Some("???".to_string()),
            ChipAttack::Fixed(n) => Some(n.to_string()),
        }
    }
}

/// Fallback max SP damage from the chip's `sp` extension table when no
/// started [`saito_battle::given::Given`] is available: EXE4 stores a flat
/// list (`sp = { ... }`), EXE5/EXE6 store `{ by_time = { ... } }`.
fn sp_max_damage(content: &Content, chip: ChipHandle) -> Option<u16> {
    let key = &content.defs.chip(chip).key;
    let sp = content.defs.extension(Registry::Chip, key, "sp")?;
    let list = match sp {
        Data::List(items) => items.as_slice(),
        Data::Map(_) => match sp.field("by_time") {
            Data::List(items) => items.as_slice(),
            _ => return None,
        },
        _ => return None,
    };
    list.iter().filter_map(Data::int).filter(|&v| v > 0).max().and_then(|v| u16::try_from(v).ok())
}

/// What attack power a list or detail strip shows for `chip`.
///
/// Mirrors the in-game chip card display (`ChipFlags::HAS_DAMAGE |
/// ChipFlags::DAMAGE_SHOWN_VARIABLE`, matching `saito-render`'s custom/tactics
/// screens and the ROM menu drawers such as EXE4 `0x08106AF6` and EXE5
/// `0x0812304C`):
/// - Chips without `HAS_DAMAGE` or `DAMAGE_SHOWN_VARIABLE` → [`ChipAttack::None`],
///   even when the raw ROM chip table carries a non-zero `damage` value
///   (e.g. EXE4/4.5 `FstGauge`, `SloGauge`, `NrthWind`, `Recov*`, `Geddon*`,
///   `Blinder`, `HolyPanl`, `PnlRetrn`, `AreaGrab`, `Atk+10`, `RockCube`,
///   EXE5 `Django*`, EXE6 `ComingRd`/`GoingRd`/`DblHero`, etc.).
/// - `DAMAGE_SHOWN_VARIABLE` → [`ChipAttack::Variable`] (`???`).
/// - Static positive `record.damage` → [`ChipAttack::Fixed`].
/// - Setup-resolved [`DamageFormula::Given`](saito_battle::content::DamageFormula::Given)
///   (SP navis, EXE4/4.5 RedSun/BlueMoon, EXE2 Darkness PA) → [`ChipAttack::Fixed`]
///   from `given` (or the chip's `sp` max table when `given` is unavailable).
/// - Any other battle-time formula (EXE4/5 DS navis, EXE5 RollSP, Muramasa,
///   CustSwrd, NumbrBl, CusVolt, EXE3 OldWood, etc.) → [`ChipAttack::Variable`].
/// - Otherwise → [`ChipAttack::None`].
pub fn chip_attack(content: &Content, given: Option<&saito_battle::given::Given>, chip: ChipHandle) -> ChipAttack {
    use saito_battle::content::DamageFormula;
    let record = content.chip(chip);
    if record.flags.has(ChipFlags::DAMAGE_SHOWN_VARIABLE) {
        return ChipAttack::Variable;
    }
    if !record.flags.has(ChipFlags::HAS_DAMAGE) {
        return ChipAttack::None;
    }
    if record.damage > 0 {
        return ChipAttack::Fixed(record.damage);
    }
    match record.formula.as_ref() {
        None => ChipAttack::None,
        Some(DamageFormula::Given(_)) => match given.and_then(|g| g.damage(chip, 0)).filter(|&d| d > 0).or_else(|| sp_max_damage(content, chip)) {
            Some(d) => ChipAttack::Fixed(d),
            None => ChipAttack::Variable,
        },
        Some(_) => ChipAttack::Variable,
    }
}

/// What a list shows of a chip: its family (the one whose icon the game
/// shows as the chip's element: its number, by which the game's icons are,
/// and its name in the game's rules), its element, its class and whether it
/// is a dark chip, its MB, its attack ([`ChipAttack`]),
/// the codes it comes in, and its place in the game's library's order (the
/// section and the place in it; none: no library lists it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChipInfo {
    pub chip: ChipHandle,
    pub family: ChipFamily,
    pub family_name: Option<String>,
    pub element: Element,
    pub class: ChipClass,
    pub dark: bool,
    pub mb: u8,
    pub attack: ChipAttack,
    pub codes: Vec<ChipCode>,
    pub library: Option<(usize, usize)>,
}

/// A place in a library's order by a chip's key (a game's library.toml:
/// `saito_content::library::Library::chip_rank`).
pub type LibraryRank<'a> = &'a dyn Fn(&str) -> Option<(usize, usize)>;

/// What a list shows of `chip`.
pub fn chip_info(content: &Content, given: Option<&saito_battle::given::Given>, chip: ChipHandle, rank: LibraryRank) -> ChipInfo {
    let record = content.chip(chip);
    let family = content.chip_icon_family(chip);
    ChipInfo {
        chip,
        family,
        family_name: content.rules().chip_families.name(family).map(str::to_string),
        element: record.element,
        class: record.class,
        dark: record.flags.has(ChipFlags::DARK),
        mb: record.mb,
        attack: chip_attack(content, given, chip),
        codes: record.codes.clone(),
        library: rank(ids::local(&content.defs.chip(chip).key)),
    }
}

/// The chips a folder's library lists for a side (`view`: every chip of the
/// game but those no folder holds; another version's is listed, and
/// refused), in the library's order, those no library lists after, by key.
pub fn library(content: &Content, game: &str, view: &View, given: Option<&saito_battle::given::Given>, rank: LibraryRank) -> Vec<ChipInfo> {
    let mut out: Vec<ChipInfo> = (0..content.defs.chips.len() as u16)
        .map(ChipHandle)
        .filter(|&id| ids::in_game(content, game, &content.defs.chip(id).key) && view.lists(id))
        .map(|id| chip_info(content, given, id, rank))
        .collect();
    out.sort_by(|a, b| by_library(content, a, b));
    out
}

fn by_library(content: &Content, a: &ChipInfo, b: &ChipInfo) -> std::cmp::Ordering {
    let key = |c: &ChipInfo| (c.library.is_none(), c.library, content.defs.chip(c.chip).key.clone());
    key(a).cmp(&key(b))
}

/// What a library's rows are sorted by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sort {
    /// The game's library's order.
    Library,
    /// The chips' names, as the caller gives them (in its language).
    Name,
    /// The code: A to Z, then `*`.
    Code,
    Mb,
    /// The family, by its number (the games' element icons' order).
    Element,
    Attack,
}

/// A library's rows: each chip of `chips` in each of its codes, sorted by
/// `sort` (`descending`: the other way), equal rows in the library's order
/// and then by code. `name`: a chip's name in the list's language (asked for
/// [`Sort::Name`] alone).
pub fn sorted(content: &Content, chips: &[ChipInfo], sort: Sort, descending: bool, name: &dyn Fn(ChipHandle) -> String) -> Vec<FolderChip> {
    let names: HashMap<ChipHandle, String> = if sort == Sort::Name { chips.iter().map(|c| (c.chip, name(c.chip).to_lowercase())).collect() } else { HashMap::new() };
    let mut rows: Vec<(&ChipInfo, ChipCode)> = chips.iter().flat_map(|c| c.codes.iter().map(move |&code| (c, code))).collect();
    rows.sort_by(|(a, x), (b, y)| {
        let first = match sort {
            Sort::Library => by_library(content, a, b),
            Sort::Name => names[&a.chip].cmp(&names[&b.chip]),
            Sort::Code => x.0.cmp(&y.0),
            Sort::Mb => a.mb.cmp(&b.mb),
            Sort::Element => a.family.cmp(&b.family),
            Sort::Attack => a.attack.cmp(&b.attack),
        };
        let first = if descending { first.reverse() } else { first };
        first.then_with(|| by_library(content, a, b)).then_with(|| x.0.cmp(&y.0))
    });
    rows.into_iter().map(|(c, code)| FolderChip::new(c.chip, code)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{PlacedProgram, exe4_content, exe5_content, exe6_content, patch_cards, program_colors, set_navicust};

    /// A named bug at a level, and one with an amount.
    fn level(key: &str, level: u8) -> Bug {
        Bug::Named { key: key.into(), extent: Extent::Level(level) }
    }

    fn amount(key: &str, amount: u32, of: Option<u32>) -> Bug {
        Bug::Named { key: key.into(), extent: Extent::Amount { amount, of } }
    }

    /// The three games, each with its groups (its versions) in the order
    /// every list shows them.
    fn games() -> [(Arc<Content>, &'static str, [&'static str; 2]); 3] {
        [(exe4_content(), "exe4", ["redsun", "bluemoon"]), (exe5_content(), "exe5", ["protoman", "colonel"]), (exe6_content(), "exe6", ["gregar", "falzar"])]
    }

    /// Each game's groups are listed in the user's order, and a new build
    /// from each is MegaMan with that version's forms and the folder a new
    /// save starts with, at the most its game allows; nothing is wrong with
    /// it.
    #[test]
    fn a_new_build_of_each_group_is_ready() {
        for (content, game, versions) in games() {
            let builds = Builds::of(&content, game).unwrap();
            assert_eq!(builds.groups.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), versions, "{game}");
            assert_eq!(builds.new_folder.chips().count(), FOLDER_SIZE, "{game}");
            for version in versions {
                let side = builds.new_build(&content, version).unwrap();
                assert_eq!(Some(side.navi(&content)), crate::first_navi(&content, game), "{game} {version}");
                assert_eq!(side.folder(&content), builds.new_folder, "{game} {version}");
                let mut checked = Checked::of(&content, game, &side);
                assert_eq!(checked.problems, Vec::new(), "{game} {version}");
                assert!(checked.ready());
                let st = *checked.stats().unwrap();
                assert_eq!((st.max_hp, st.hp, st.reg_up, st.mega_level, st.giga_level), (1000, 1000, 50, 5, 1), "{game} {version}");
                // Nothing installed: nothing added, no ability, no bug.
                let o = checked.overview(&content, &side).unwrap();
                assert_eq!((o.hp, o.mega, o.giga, o.regular_memory), (Stat { base: 1000, value: 1000 }, Stat { base: 5, value: 5 }, Stat { base: 1, value: 1 }, Stat { base: 50, value: 50 }));
                assert_eq!((o.attack.value, o.rapid.value, o.charge.value), (1, 1, 1), "{game} {version}");
                assert_eq!((o.abilities.len(), o.bugs.len()), (0, 0), "{game} {version}");
                assert_eq!(o.tag_memory, (game == "exe6").then_some(60), "{game}");
                // Made again as built, it is the same: no fact to mend.
                let mut again = side.clone();
                assert_eq!(builds.as_built(&content, &mut again), Vec::<String>::new(), "{game} {version}");
            }
            assert!(builds.new_build(&content, "nowhere").unwrap_err().contains("no version"));
        }
    }

    /// A side without its patch cards, in each game (`Side::without_patch_cards`:
    /// what a match played with patch cards off plays). The list its rules
    /// keep them in is empty, whatever a card is there (EXE6's and EXE5's a
    /// card, EXE4's a card in its slot), and no other fact of the side
    /// changes. It is the build before it had the card, by what its round
    /// starts with (which the card had changed) and by its cards' MB, and
    /// nothing is wrong with it. A side with no cards is the same without
    /// them.
    #[test]
    fn a_side_without_its_patch_cards() {
        let entry = |h: EntryHandle| Fact::Value(Value::Def(Registry::Entry, h.0));
        for (content, game, versions) in games() {
            let builds = Builds::of(&content, game).unwrap();
            let plain = builds.new_build(&content, versions[0]).unwrap();
            let cards = match game {
                "exe4" => {
                    let custom2 = ids::entry(&content, game, facts::PATCH_CARDS, "017-custom2").unwrap();
                    vec![Fact::Record(vec![("card", entry(custom2)), ("slot", Fact::Value(Value::Int(0)))])]
                }
                "exe5" => patch_cards(&content, game, "quaker"),
                _ => patch_cards(&content, game, "canodumb"),
            };
            let mut with = plain.clone();
            with.set_fact(&content, facts::PATCH_CARDS, &cards).unwrap();
            assert_eq!(Checked::of(&content, game, &with).problems, Vec::new(), "{game}");
            let bare = with.without_patch_cards(&content);
            assert_ne!(bare, with, "{game}");
            // The list is empty, and every other fact is as it was.
            for f in facts::fields(&content) {
                let (was, is) = (with.facts.get(&content, f.name), bare.facts.get(&content, f.name));
                if f.name == facts::PATCH_CARDS {
                    assert_eq!(is, Some(Stated::List(Vec::new())), "{game}");
                } else {
                    assert_eq!(was, is, "{game}: {}", f.name);
                }
            }
            // The build before it had the card.
            let looked = |side: &Side| {
                let mut checked = Checked::of(&content, game, side);
                assert_eq!(checked.problems, Vec::new(), "{game}");
                let used = checked.overview(&content, side).unwrap().budget(facts::PATCH_CARDS).map(|b| b.count.used);
                (*checked.stats().unwrap(), used)
            };
            let (of_plain, of_with, of_bare) = (looked(&plain), looked(&with), looked(&bare));
            assert_eq!(of_bare, of_plain, "{game}");
            assert_ne!(of_with.0, of_plain.0, "{game}: the card changes what the round starts with");
            // (EXE4's cards go by their slots: its list has no MB to count.)
            assert!(of_with.1 > of_bare.1 || game == "exe4", "{game}: the cards' MB");
            // A side with none is the same without them, and taking them
            // out twice is taking them out.
            assert_eq!(looked(&plain.without_patch_cards(&content)), of_plain, "{game}");
            assert_eq!(bare.without_patch_cards(&content), bare, "{game}");
        }
    }

    /// A build may hold either version's Giga chips (docs/design/versions.md
    /// §2.1): the folder rules take the other version's, and a ruleset of
    /// one version per build says the build mixes them.
    #[test]
    fn a_build_holds_either_versions_giga_chips() {
        for (content, game, versions, own) in [
            (exe4_content(), "exe4", ["redsun", "bluemoon"], ["redsun", "bluemoon"]),
            (exe5_content(), "exe5", ["protoman", "colonel"], ["dethphnx", "phoenix"]),
            (exe6_content(), "exe6", ["gregar", "falzar"], ["colforce", "hubbatc"]),
        ] {
            let builds = Builds::of(&content, game).unwrap();
            let rulesets = crate::ruleset::Rulesets::of(&content, game).unwrap();
            let chip = |key: &str| ids::chip(&content, game, key).unwrap();
            for (v, version) in versions.iter().enumerate() {
                let mut side = builds.new_build(&content, version).unwrap();
                let mut folder = side.folder(&content);
                let theirs = chip(own[1 - v]);
                folder.chips[0] = Some(FolderChip::new(theirs, content.chip(theirs).codes[0]));
                side.set_folder(&content, &folder).unwrap();
                assert_eq!(Checked::of(&content, game, &side).problems, Vec::new(), "{game} {version}");
                let under = Checked::under(&content, game, &side, &rulesets, rulesets.first()).problems;
                assert!(matches!(&under[..], [p] if matches!(&p.what, Wrong::Mixed { items, .. } if items.contains(&(Registry::Chip, crate::ruleset::Item::of(theirs.0))))), "{game} {version}: {under:?}");
            }
        }
    }

    /// The facts of forms a build chooses (the editor's selector,
    /// docs/design/versions.md §2.1): EXE6's Cybeast (one of two, always
    /// one, at the head) and Crosses (up to the Cross window's five of
    /// MegaMan's ten), EXE4's and EXE5's souls (up to the soul button's
    /// twelve), each in the battle's order, both versions' offered. A new
    /// build from a group has its version's; one chosen in or out keeps the
    /// battle's order, a full list takes no more, and the Cybeast is the
    /// side's version (EXE6's: its rules' own fact).
    #[test]
    fn a_build_chooses_its_forms() {
        let red = ["rollsoul", "gutssoul", "windsoul", "searchsoul", "firesoul", "thundersoul"];
        let blue = ["protosoul", "numbersoul", "metalsoul", "junksoul", "aquasoul", "woodsoul"];
        let protoman = ["protosoul", "gyrosoul", "searchsoul", "napalmsoul", "magnetsoul", "meddysoul"];
        let colonel = ["colonelsoul", "shadowsoul", "numbersoul", "tomahawksoul", "knightsoul", "toadsoul"];
        let gregar = ["heatcross", "eleccross", "slashcross", "erasecross", "chargecross"];
        let falzar = ["spoutcross", "tomahawkcross", "tengucross", "groundcross", "dustcross"];
        // (The game, the fact that lists the forms, its room, the versions and each one's forms.)
        let games: [(Arc<Content>, &str, &str, usize, [&str; 2], [&[&str]; 2]); 3] = [
            (exe4_content(), "exe4", "souls", 12, ["redsun", "bluemoon"], [&red, &blue]),
            (exe5_content(), "exe5", "souls", 12, ["protoman", "colonel"], [&protoman, &colonel]),
            (exe6_content(), "exe6", "crosses", 5, ["gregar", "falzar"], [&gregar, &falzar]),
        ];
        for (content, game, fact, room, versions, forms) in games {
            let builds = Builds::of(&content, game).unwrap();
            let names = |list: &[FormHandle]| list.iter().map(|&h| ids::local(&content.defs.form(h).key).to_string()).collect::<Vec<_>>();
            let of = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
            let mut side = builds.new_build(&content, versions[0]).unwrap();
            let choices = builds.form_choices(&content, &side);
            let facts: Vec<(&str, usize, bool)> = choices.iter().map(|c| (c.fact.as_str(), c.room, c.one)).collect();
            let all: Vec<String> = [forms[0], forms[1]].concat().iter().map(|s| s.to_string()).collect();
            if game == "exe6" {
                assert_eq!(facts, [("cybeast", 1, true), ("crosses", 5, false)], "{game}");
                assert_eq!(names(&choices[0].forms), ["gregar-beast", "falzar-beast"], "{game}");
            } else {
                assert_eq!(facts, [(fact, room, false)], "{game}");
            }
            let list = choices.iter().find(|c| c.fact == fact).unwrap();
            assert_eq!(names(&list.forms), all, "{game}: both versions', in the battle's order");
            for (v, version) in versions.iter().enumerate() {
                let new = builds.new_build(&content, version).unwrap();
                assert_eq!(names(&builds.chosen_forms(&content, &new, fact)), of(forms[v]), "{game} {version}");
                assert_eq!(new.version(&content), (game == "exe6").then_some(*version), "{game}: the Cybeast's version");
            }
            // One of the other version's chosen in goes in its place in the battle's order; taken out again, the
            // version's own are left.
            let theirs = ids::form(&content, game, forms[1][0]).unwrap();
            let mine = ids::form(&content, game, forms[0][0]).unwrap();
            if room == 5 {
                assert!(!builds.choose_form(&content, &mut side, fact, theirs), "{game}: the window's five are full");
                assert!(builds.choose_form(&content, &mut side, fact, mine));
            }
            assert!(builds.choose_form(&content, &mut side, fact, theirs), "{game}");
            let chosen = names(&builds.chosen_forms(&content, &side, fact));
            assert_eq!(chosen.last().map(String::as_str), Some(forms[1][0]), "{game}");
            assert_eq!(Checked::of(&content, game, &side).problems, Vec::new(), "{game}: a build may mix them");
            assert!(builds.choose_form(&content, &mut side, fact, theirs));
            if game == "exe6" {
                // The Cybeast: one always, the side's version.
                let falzar_beast = ids::form(&content, game, "falzar-beast").unwrap();
                assert!(builds.choose_form(&content, &mut side, "cybeast", falzar_beast));
                assert!(!builds.choose_form(&content, &mut side, "cybeast", falzar_beast), "already chosen");
                assert_eq!((side.version(&content), builds.chosen_forms(&content, &side, "cybeast")), (Some("falzar"), vec![falzar_beast]));
                assert!(!builds.choose_form(&content, &mut side, "cybeast", theirs), "a Cross is no Cybeast");
                // No Cybeast: the round doesn't start.
                side.set_fact(&content, "cybeast", &[Fact::Value(Value::Nil)]).unwrap();
                assert_eq!(Checked::of(&content, game, &side).problems.iter().map(|p| &p.what).collect::<Vec<_>>(), [&Wrong::Unstated]);
            }
        }
    }

    /// The Bass-Cross MegaMan card is one card with a variant of each version (EXE6's card 117, EXE5's 111: each
    /// version's ROM its own card table's entry; the user: "it's actually just the same card, but with different
    /// effects depending on version of the game"), which a build chooses for the card (docs/design/versions.md §2.1,
    /// §3.1). A build holds either with nothing wrong, and has the effects of no version's (NormBody, TriBustr, the
    /// MegFld-2 bug) and its variant's own: Gregar's and Team ProtoMan's HP+200, SprArmr and the rapid buster,
    /// Falzar's and Team Colonel's HP+20%, FlotShoe and their own charged shot, whatever its forms. Its variant
    /// changed, the card stays where it was and has the other's effects.
    #[test]
    fn bass_cross_megamans_effects_are_its_variants() {
        for (content, game, versions) in [(exe6_content(), "exe6", ["gregar", "falzar"]), (exe5_content(), "exe5", ["protoman", "colonel"])] {
            let builds = Builds::of(&content, game).unwrap();
            let card = ids::entry(&content, game, facts::PATCH_CARDS, "bass-cross-megaman").unwrap();
            let other = ids::entry(&content, game, facts::PATCH_CARDS, if game == "exe6" { "canodumb" } else { "billy" }).unwrap();
            assert_eq!(crate::ruleset::variants_of(&content, Registry::Entry, card.0), versions, "{game}");
            assert!(crate::ruleset::variants_of(&content, Registry::Entry, other.0).is_empty(), "{game}");
            let other_name = ids::name_of(&content, Registry::Entry, other.0).unwrap();
            let cards = |variant: &str| format!("{other_name},bass-cross-megaman/{variant}");
            // The kind of the card's effect at place `i` of its list.
            let kind_at = |i: usize| {
                let d = content.defs.definitions.get(Registry::Entry, &content.defs.entry(card).key).unwrap();
                let saito_content_api::Data::List(effects) = d.spec.field("effects") else { panic!("{game}: its effects") };
                effects[i].field("kind").str().unwrap().to_string()
            };
            // What the build comes to: its HP, its Mega chips, its abilities (the card's by their kinds) and its
            // charged shot.
            let looked = |side: &Side| {
                let mut checked = Checked::of(&content, game, side);
                assert_eq!(checked.problems, Vec::new(), "{game}");
                let charge = checked.stats().unwrap().weapons.charge_shot;
                let o = checked.overview(&content, side).unwrap();
                let abilities: Vec<String> = o
                    .abilities
                    .iter()
                    .map(|s| match *s {
                        Source::Effect(h, i) if h == card => kind_at(i),
                        Source::Effect(..) | Source::Entry(_) | Source::Named(_) => "another's".to_string(),
                    })
                    .collect();
                ((o.hp.value, o.mega.value, abilities), charge)
            };
            // The HP the other card leaves (the card before it in the list).
            let before = {
                let mut side = builds.new_build(&content, versions[0]).unwrap();
                side.set_fact(&content, facts::PATCH_CARDS, &patch_cards(&content, game, other_name)).unwrap();
                looked(&side).0.0
            };
            // A version's own: Gregar's and Team ProtoMan's HP+200 and SprArmr, Falzar's and Team Colonel's HP+20% and
            // FlotShoe (and in EXE5 each team's Hub Style, which the card screen doesn't show); with no version's
            // NormBody first.
            let own = |version: &str| -> (i32, i32, Vec<String>) {
                let (hp, first) = if ["gregar", "protoman"].contains(&version) { (before + 200, "super_armor") } else { (before * 6 / 5, "float_shoes") };
                let mut abilities: Vec<String> = ["body", first, "b_button", "charged_shot"].map(str::to_string).to_vec();
                if game == "exe5" {
                    abilities.push("hub_style".into());
                }
                (hp, 3, abilities)
            };
            for (v, version) in versions.iter().enumerate() {
                // (Of the other group's forms: the card's variant alone decides.)
                let mut side = builds.new_build(&content, versions[1 - v]).unwrap();
                side.set_fact(&content, facts::PATCH_CARDS, &patch_cards(&content, game, &cards(version))).unwrap();
                let (seen, charge) = looked(&side);
                assert_eq!(seen, own(version), "{game} {version}");
                let switched = versions[1 - v];
                side.set_fact(&content, facts::PATCH_CARDS, &patch_cards(&content, game, &cards(switched))).unwrap();
                assert_eq!(side.facts.get(&content, facts::PATCH_CARDS).map(|l| l.defs()), Some(vec![other.0, card.0]), "{game}: the card stays");
                let (seen, switched_charge) = looked(&side);
                assert_eq!(seen, own(switched), "{game} {version} made {switched}");
                assert_ne!(switched_charge, charge, "{game} {version} made {switched}: the other's charged shot");
            }
        }
    }

    /// EXE6's overview: what the NaviCust's programs and a patch card add to
    /// the navi's numbers, what gives it its abilities, its bugs by name and
    /// level, and the patch cards' MB.
    #[test]
    fn an_overview_says_what_a_build_comes_to() {
        let content = exe6_content();
        let builds = Builds::of(&content, "exe6").unwrap();
        let program = |name: &str| ids::entry(&content, "exe6", "navicust_programs", name).unwrap();
        let placed = |name: &str, color: &str, x: u8, y: u8| {
            let color = program_colors(&content, program(name)).iter().position(|c| *c == color).unwrap() as u8;
            PlacedProgram { program: program(name), color, x, y, rotation: 0, compressed: false }
        };
        let overview = |side: &Side| Checked::of(&content, "exe6", side).overview(&content, side).unwrap();
        // UnderSht on the command line, Attack+1 and HP+100 off it: no bug.
        let mut side = builds.new_build(&content, "falzar").unwrap();
        set_navicust(&content, &mut side, &[placed("undersht", "white", 1, 3), placed("attack-1", "pink", 5, 2), placed("hp-100", "white", 3, 2)], 2);
        let o = overview(&side);
        assert_eq!((o.hp, o.attack), (Stat { base: 1000, value: 1100 }, Stat { base: 1, value: 2 }));
        assert_eq!((o.hp.added(), o.attack.added(), o.mega.added()), (100, 1, 0));
        assert_eq!(o.abilities, [Source::Entry(program("undersht"))]);
        assert_eq!(o.bugs, Vec::new());
        // UnderSht off the command line: its bug at level 1, and no UnderSht.
        set_navicust(&content, &mut side, &[placed("undersht", "white", 1, 2)], 2);
        let o = overview(&side);
        assert_eq!(o.abilities, Vec::new());
        assert_eq!(o.bugs, [level("step_bug", 1)]);
        let text = |key: &str| content.strings.text(BUGS_TABLE, key);
        assert_eq!(text("step_bug"), Some("いどうバグ"));
        // A patch card's effect of the kind that writes the bug's stat takes
        // its place: BomBoy's fixes the step bug (no bug of it left; its
        // charged-shot reset drawback is not a real NaviStats bug and is
        // omitted, S-295), and BeastMan's is the step bug again, the same bug
        // by the same name. A fix is no ability.
        let card = |name: &str| ids::entry(&content, "exe6", "patch_cards", name).unwrap();
        let with = |cards: &str| {
            let mut side = side.clone();
            side.set_fact(&content, "patch_cards", &patch_cards(&content, "exe6", cards)).unwrap();
            overview(&side)
        };
        let fixed = with("bomboy");
        assert_eq!(fixed.bugs, Vec::new());
        assert_eq!(fixed.abilities, [Source::Effect(card("bomboy"), 0)]);
        assert_eq!(with("beastman").bugs, [level("step_bug", 1)]);
        // The NaviCust's HP bug (an HP program on the command line) is two
        // bugs: the HP drain in the fight, and a hit's HP bug. A card's
        // drain adds: EraseMan's 1 more makes the one bug level 2. Kettle's
        // 0 clears the drain and leaves the hit's, and its own bug is the
        // custom screen's damage, 40.
        set_navicust(&content, &mut side, &[placed("hp-100", "white", 3, 4)], 2);
        assert_eq!(overview(&side).bugs, [level("hp_drain", 1), level("hit_status.hp_bug", 1)]);
        assert_eq!((text("hp_drain"), text("hit_status.hp_bug"), text("custom_damage")), (Some("バトルHPバグ"), Some("ダメージHPバグ"), Some("カスタムダメージ")));
        let with = |cards: &str| {
            let mut side = side.clone();
            side.set_fact(&content, "patch_cards", &patch_cards(&content, "exe6", cards)).unwrap();
            overview(&side)
        };
        assert_eq!(with("eraseman").bugs, [level("hp_drain", 2), level("hit_status.hp_bug", 1)]);
        assert_eq!(with("kettle").bugs, [level("hit_status.hp_bug", 1), amount("custom_damage", 40, None)]);
        // Cragger's is the hit's HP bug again, and BombCorn's a hit's
        // confusion in its place.
        assert_eq!(with("cragger").bugs, [level("hp_drain", 1), level("hit_status.hp_bug", 1)]);
        assert_eq!(with("bombcorn").bugs, [level("hp_drain", 1), level("hit_status.confuse", 1)]);
        // A link navi's cards do nothing: nothing of them is listed but their MB.
        let mut link = side.clone();
        link.set_fact(&content, "patch_cards", &patch_cards(&content, "exe6", "beastman")).unwrap();
        set_navicust(&content, &mut link, &[], 2);
        builds.set_navi(&content, &mut link, ids::navi(&content, "exe6", "elecman").unwrap()).unwrap();
        let o = overview(&link);
        assert_eq!((o.abilities.len(), o.bugs.len(), o.budget("patch_cards").map(|b| b.count.used)), (0, 0, Some(33)));
        // A patch card: its MB against the list's, its lines under the
        // abilities as its effects, and what it does to the numbers.
        set_navicust(&content, &mut side, &[], 2);
        side.set_fact(&content, "patch_cards", &patch_cards(&content, "exe6", "canodumb")).unwrap();
        let canodumb = ids::entry(&content, "exe6", "patch_cards", "canodumb").unwrap();
        let o = overview(&side);
        let budget = o.budget("patch_cards").unwrap().clone();
        assert_eq!((budget.count, budget.once, budget.cost_of(&content, canodumb)), (Count { used: 10, limit: 80 }, true, 10));
        assert_eq!((o.hp, o.attack), (Stat { base: 1000, value: 960 }, Stat { base: 1, value: 2 }));
        assert!(matches!(o.abilities[..], [Source::Effect(card, _)] if card == canodumb), "{:?}", o.abilities);
        assert_eq!(budget.refusal(&content, &side, canodumb), Some(EntryRefusal::Installed));
        let other = ids::entry(&content, "exe6", "patch_cards", "amonicul").unwrap();
        assert_eq!(budget.refusal(&content, &side, other), None);
        let tight = Budget { count: Count { used: 70, limit: 80 }, ..budget };
        assert_eq!(tight.refusal(&content, &side, other), Some(EntryRefusal::Needs { needs: 16, free: 10 }));
    }

    /// A patch card's bug is listed as the bug it is: by the name the
    /// NaviCust's bug of the same stat has, or by its own where only cards
    /// bring it, at its level or with its amount. An ordinary effect that a
    /// card marks as a drawback stays the card's line, and a bug slot's
    /// value that is no bug is an ability.
    #[test]
    fn a_cards_bug_is_listed_as_the_bug_it_is() {
        let content = exe6_content();
        let mut clean = Builds::of(&content, "exe6").unwrap().new_build(&content, "falzar").unwrap();
        set_navicust(&content, &mut clean, &[], 2);
        let card = |name: &str| ids::entry(&content, "exe6", "patch_cards", name).unwrap();
        let with = |cards: &str| {
            let mut side = clean.clone();
            side.set_fact(&content, "patch_cards", &patch_cards(&content, "exe6", cards)).unwrap();
            Checked::of(&content, "exe6", &side).overview(&content, &side).unwrap().bugs
        };
        let text = |key: &str| content.strings.text(BUGS_TABLE, key);
        // On or off: level 1. DarkMan's custom damage is no level's: 50.
        assert_eq!(with("darkman"), [level("step_bug", 1), amount("custom_damage", 50, None)]);
        assert_eq!(with("volcano"), [level("emotion_bug", 1)]);
        assert_eq!((with("cragger"), text("hit_status.hp_bug")), (vec![level("hit_status.hp_bug", 1)], Some("ダメージHPバグ")));
        assert_eq!((with("bombcorn"), text("hit_status.confuse")), (vec![level("hit_status.confuse", 1)], Some("ダメージこんらん")));
        // The battle start's bug at 1 and at 2; ColorMan's lost B+Back shield
        // is an ability removal, not a bug (S-295).
        assert_eq!(with("count"), [level("status_bug", 2)]);
        assert_eq!(with("colorman"), [level("status_bug", 1)]);
        // Ability-disabling drawbacks (FloatShoes/AirShoes/SuperArmor OFF) are
        // omitted from bugs (matching EXE6 0x08142630); SlowGauge is an active
        // non-default ability, not a bug.
        assert_eq!(with("miney"), Vec::new());
        assert_eq!(with("bowlman"), Vec::new());
        assert_eq!(with("jelly"), Vec::new());
        let jelly_side = {
            let mut s = clean.clone();
            s.set_fact(&content, "patch_cards", &patch_cards(&content, "exe6", "jelly")).unwrap();
            s
        };
        let jelly_ov = Checked::of(&content, "exe6", &jelly_side).overview(&content, &jelly_side).unwrap();
        assert!(jelly_ov.abilities.contains(&Source::Effect(card("jelly"), 3)), "SlowGauge is listed as an ability: {:?}", jelly_ov.abilities);
        // When a patch card disables a NaviCust ability (FloatShoes), the
        // disabled NaviCust program is removed from compiled abilities too.
        let flotshoe = ids::entry(&content, "exe6", "navicust_programs", "flotshoe").unwrap();
        let mut with_float = clean.clone();
        let float_color = program_colors(&content, flotshoe).iter().position(|c| *c == "pink").unwrap() as u8;
        set_navicust(&content, &mut with_float, &[PlacedProgram { program: flotshoe, color: float_color, x: 3, y: 3, rotation: 0, compressed: true }], 2);
        assert_eq!(Checked::of(&content, "exe6", &with_float).overview(&content, &with_float).unwrap().abilities, [Source::Entry(flotshoe)]);
        with_float.set_fact(&content, "patch_cards", &patch_cards(&content, "exe6", "bowlman")).unwrap();
        let disabled_ov = Checked::of(&content, "exe6", &with_float).overview(&content, &with_float).unwrap();
        assert!(!disabled_ov.abilities.contains(&Source::Entry(flotshoe)), "BowlMan disables NaviCust FlotShoe: {:?}", disabled_ov.abilities);
        assert_eq!(disabled_ov.bugs, Vec::new());
        // The drains at their own levels: of two cards', the later is the
        // one that holds (as its write is).
        assert_eq!((with("japanman"), text("custom_hp_drain")), (vec![level("custom_hp_drain", 2)], Some("カスタムHPバグ")));
        assert_eq!(with("eraseman"), [level("hp_drain", 1)]);
        // The cracked trail is the NaviCust's panel bug, but at 1 step in 8
        // where its level 1 is 2; grass is a trail only cards bring; and 4
        // blank shots of 16 are fewer than the buster bug's level 1.
        assert_eq!((with("dustman"), text("panel_trail.crack")), (vec![amount("panel_trail.crack", 1, Some(8))], Some("パネルバグ")));
        assert_eq!((with("spidy"), text("panel_trail.grass")), (vec![amount("panel_trail.grass", 2, Some(8))], Some("いどうでクサムラ")));
        assert_eq!((with("knigtman"), text("buster_blanks")), (vec![amount("buster_blanks", 4, Some(16))], Some("バスターからうち")));
        // Two cards' bugs, and one card's fix of the other's: Kettle clears
        // EraseMan's drain (the later write), and brings its own.
        assert_eq!(with("eraseman, kettle"), [amount("custom_damage", 40, None)]);
        assert_eq!(with("kettle, eraseman"), [amount("custom_damage", 40, None), level("hp_drain", 1)]);

        // EXE5: the NaviCust's custom bug is the custom screen's damage, at
        // its level; a card's is the same bug with its own damage, in its
        // place (the card's write is the one that holds).
        let content = exe5_content();
        let mut clean = Builds::of(&content, "exe5").unwrap().new_build(&content, "colonel").unwrap();
        set_navicust(&content, &mut clean, &[], 2);
        let megfldr1 = ids::entry(&content, "exe5", "navicust_programs", "megfldr1").unwrap();
        let bugs = |side: &Side| {
            let mut checked = Checked::of(&content, "exe5", side);
            if checked.problems.is_empty() { checked.overview(&content, side).map(|o| (o.bugs, o.abilities)) } else { None }
        };
        // (MegFldr1 turned and somewhere off the command line: its bug alone.)
        let bugged = (0..4 * 49u8)
            .map(|at| {
                let mut side = clean.clone();
                // (Color 1 is green, the obtainable color of MegFldr1 in EXE5.)
                set_navicust(&content, &mut side, &[PlacedProgram { program: megfldr1, color: 1, x: at % 7, y: at / 7 % 7, rotation: at / 49, compressed: false }], 2);
                side
            })
            .find(|side| bugs(side).is_some_and(|(bugs, _)| bugs == [level("custom_damage", 1)]))
            .expect("MegFldr1 placed off the command line brings the custom bug");
        let card = |name: &str| ids::entry(&content, "exe5", "patch_cards", name).unwrap();
        let with = |side: &Side, cards: &str| {
            let mut side = side.clone();
            side.set_fact(&content, "patch_cards", &patch_cards(&content, "exe5", cards)).unwrap();
            bugs(&side).unwrap()
        };
        assert_eq!(with(&bugged, "bugtank").0, [amount("custom_damage", 50, None)]);
        // Cloudy clears the custom bug; its Super Armor OFF drawback is not a
        // bug (S-295).
        assert_eq!(with(&bugged, "cloudy").0, Vec::new());
        // EXE5 FloatShoes OFF (Mettaur/Gaia) is omitted from bugs, while
        // SnowBlow's SlowGauge is listed under abilities (matching 0x0813814C).
        assert_eq!(with(&clean, "gaia").0, Vec::new());
        let (snow_bugs, snow_abilities) = with(&clean, "snowblow");
        assert_eq!(snow_bugs, Vec::new());
        assert!(snow_abilities.contains(&Source::Effect(card("snowblow"), 2)), "EXE5 SlowGauge is listed as an ability: {snow_abilities:?}");
        // The buster bug's own shots (4 blank, 2 charged) are its level 1;
        // any others, the blank shots of 16.
        assert_eq!(with(&clean, "zomon").0, [level("buster_blanks", 1)]);
        assert_eq!(with(&clean, "junkman").0, [amount("buster_blanks", 4, Some(16))]);
        assert_eq!(with(&clean, "appley").0, [amount("buster_blanks", 1, Some(16)), level("emotion_bug", 1)]);
        let text = |key: &str| content.strings.text(BUGS_TABLE, key);
        assert_eq!((with(&clean, "lark").0, text("hit_status.blind")), (vec![level("hit_status.blind", 1)], Some("ダメージもうもく")));
        assert_eq!((with(&clean, "whirly").0, text("panel_trail.water")), (vec![amount("panel_trail.water", 2, Some(8))], Some("いどうで水")));
        // BrushMan's holy trail is no bug: an ability, the card's line.
        let (bugs, abilities) = with(&clean, "brushman");
        assert_eq!((bugs, abilities.contains(&Source::Effect(card("brushman"), 2))), (Vec::new(), true));
    }

    /// Every bug a game has, whoever brings it, has its name in the game's
    /// strings (the `bugs` table), in each language the content has, and no
    /// name there is of no bug. The bugs are the NaviCust's (the rules' list,
    /// each under the names the rules give it) and those the game's patch
    /// cards bring (each card alone on a build). A bug a card brings is named
    /// by the key of the card effect's own line, where the game's cards have
    /// lines. The names are full names: one bug that the games' cards name
    /// alike reads alike in the three games.
    #[test]
    fn every_bug_has_its_name() {
        use std::collections::BTreeSet;
        let mut names: HashMap<(&str, String), String> = HashMap::new();
        for (content, game, versions) in games() {
            let programs = saito_battle::behavior::content_module_data(&content, &format!("{game}:rules/navicust/programs")).unwrap().unwrap();
            let mut bugs: BTreeSet<String> = BTreeSet::new();
            for bug in items(programs.field("BUGS")) {
                let Data::Str(bug) = bug else { panic!("{bug:?}") };
                match programs.field("BUG_NAMES").field(bug) {
                    Data::List(named) => bugs.extend(named.iter().map(|n| n.field("name").str().unwrap().to_string())),
                    _ => drop(bugs.insert(bug.clone())),
                }
            }
            assert!(bugs.len() >= 10, "{game}");
            // The cards' bugs: each card alone on a build with no NaviCust.
            let builds = Builds::of(&content, game).unwrap();
            let mut clean = builds.new_build(&content, versions[0]).unwrap();
            clean.set_fact(&content, "navicust_programs", &[]).unwrap();
            let mut carded = 0;
            for card in content.defs.entries_of("patch_cards") {
                let mut side = clean.clone();
                match &builds.slots {
                    Some(slots) => drop(slots.put(&content, &mut side, card).unwrap()),
                    None => side.set_fact(&content, "patch_cards", &[Fact::Record(vec![("card", Fact::Value(Value::Def(Registry::Entry, card.0)))])]).unwrap(),
                }
                let o = Checked::of(&content, game, &side).overview(&content, &side).unwrap();
                let named: Vec<&String> = o.bugs.iter().filter_map(|b| if let Bug::Named { key, .. } = b { Some(key) } else { None }).collect();
                carded += usize::from(!named.is_empty());
                for key in named {
                    let line = content.strings.text("patch_card_effects", key);
                    assert!(builds.slots.is_some() || line.is_some(), "{game}: the bug {key} is no card effect's line");
                    bugs.insert(key.clone());
                }
            }
            match game {
                "exe6" => assert_eq!(carded, 42),
                "exe5" => assert_eq!(carded, 31),
                _ => assert!(carded > 0),
            }
            for lang in ["ja", "zh-Hans"] {
                let path = format!("{}/../../content/{game}/locales/{lang}.toml", env!("CARGO_MANIFEST_DIR"));
                let table: toml::Table = toml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
                let named: BTreeSet<String> = table[BUGS_TABLE].as_table().unwrap().keys().cloned().collect();
                assert_eq!(named, bugs, "{path}");
            }
            for bug in bugs {
                let name = content.strings.text(BUGS_TABLE, &bug).unwrap_or_else(|| panic!("{game}: no name for the bug {bug}"));
                assert!(!name.is_empty(), "{game}: empty name for the bug {bug}");
                names.insert((game, bug), name.to_string());
            }
        }
        let name = |game: &'static str, bug: &str| names[&(game, bug.to_string())].as_str();
        // The same bug by what it writes, the same name, whichever game has
        // it and whoever brings it there; and the three custom bugs, which
        // write three stats, three names.
        assert_eq!((name("exe6", "step_bug"), name("exe5", "step_bug"), name("exe4", "move")), ("いどうバグ", "いどうバグ", "いどうバグ"));
        assert_eq!((name("exe6", "hp_drain"), name("exe5", "hp_drain"), name("exe4", "hp")), ("バトルHPバグ", "バトルHPバグ", "バトルHPバグ"));
        assert_eq!((name("exe6", "hit_status.hp_bug"), name("exe5", "hit_status.hp_bug")), ("ダメージHPバグ", "ダメージHPバグ"));
        assert_eq!((name("exe6", "custom"), name("exe6", "custom_damage"), name("exe5", "custom_damage")), ("カスタムバグ", "カスタムダメージ", "カスタムダメージ"));
        assert_eq!((name("exe6", "custom_hp_drain"), name("exe5", "custom_hp_drain"), name("exe4", "custom")), ("カスタムHPバグ", "カスタムHPバグ", "カスタムHPバグ"));
        assert_eq!((name("exe6", "buster_blanks"), name("exe5", "panel_trail.crack"), name("exe4", "panel")), ("バスターからうち", "パネルバグ", "パネルバグ"));
    }

    /// A chip's row, and a library's rows sorted.
    #[test]
    fn a_library_lists_and_sorts_its_chips() {
        let content = exe6_content();
        let builds = Builds::of(&content, "exe6").unwrap();
        let side = builds.new_build(&content, "gregar").unwrap();
        let mut checked = Checked::of(&content, "exe6", &side);
        let view = checked.folder_view(&content, &side.folder(&content)).unwrap();
        let given = checked.given();
        // (A library's order for the test: three chips' places, the rest
        // none.)
        let rank = |key: &str| ["cannon", "hicannon", "m-cannon"].iter().position(|k| *k == key).map(|i| (0, i));
        let chip = |key: &str| ids::chip(&content, "exe6", key).unwrap();
        let cannon = chip_info(&content, given, chip("cannon"), &rank);
        assert_eq!((cannon.family_name.as_deref(), cannon.class, cannon.dark, cannon.attack, cannon.library), (Some("null"), ChipClass::Standard, false, ChipAttack::Fixed(40), Some((0, 0))));
        assert_eq!(cannon.codes.iter().map(|c| c.letter()).collect::<String>(), "ABC*");
        assert_eq!(chip_info(&content, given, chip("firebrn1"), &rank).family_name.as_deref(), Some("fire"));
        let chips = library(&content, "exe6", &view, given, &rank);
        assert!(chips.len() > 250 && chips.iter().all(|c| view.lists(c.chip)));
        assert_eq!(chips[..3].iter().map(|c| c.chip).collect::<Vec<_>>(), [chip("cannon"), chip("hicannon"), chip("m-cannon")]);
        // The other version's Giga chips are listed (and a build may hold them).
        assert!(chips.iter().any(|c| c.chip == chip("falzar")), "{:?}", view.refusal(chip("falzar")));
        let name = |c: ChipHandle| crate::names::chip(&content, c).to_string();
        let rows = sorted(&content, &chips, Sort::Library, false, &name);
        assert_eq!(rows[..4].iter().map(|c| (c.id, c.code.letter())).collect::<Vec<_>>(), [(chip("cannon"), 'A'), (chip("cannon"), 'B'), (chip("cannon"), 'C'), (chip("cannon"), '*')]);
        assert_eq!(rows.len(), chips.iter().map(|c| c.codes.len()).sum::<usize>());
        let by = |sort: Sort, descending: bool| sorted(&content, &chips, sort, descending, &name);
        // The other way, the library's order is the other way too (each chip's codes still A to Z).
        let back = by(Sort::Library, true);
        assert_eq!(back.iter().map(|c| c.id).collect::<Vec<_>>(), rows.iter().rev().map(|c| c.id).collect::<Vec<_>>());
        assert_eq!(back.iter().rev().take(4).map(|c| c.code.letter()).collect::<String>(), "*CBA");
        let mb = |c: &FolderChip| content.chip(c.id).mb;
        assert!(by(Sort::Mb, false).windows(2).all(|w| mb(&w[0]) <= mb(&w[1])));
        assert!(by(Sort::Mb, true).windows(2).all(|w| mb(&w[0]) >= mb(&w[1])));
        assert!(by(Sort::Attack, true).windows(2).all(|w| chip_attack(&content, given, w[0].id) >= chip_attack(&content, given, w[1].id)));
        assert!(by(Sort::Code, false).windows(2).all(|w| w[0].code.0 <= w[1].code.0));
        assert!(by(Sort::Element, false).windows(2).all(|w| content.chip(w[0].id).family <= content.chip(w[1].id).family));
        assert!(by(Sort::Name, false).windows(2).all(|w| name(w[0].id).to_lowercase() <= name(w[1].id).to_lowercase()));
        // The marks of a folder's entries.
        let folder = Folder { regular: Some(4), tags: Some((7, 2)), ..side.folder(&content) };
        assert_eq!([2, 4, 7, 9].map(|e| mark(&folder, e)), [Some(Mark::Tag2), Some(Mark::Regular), Some(Mark::Tag1), None]);
    }

    /// A build is set to what every build is: the facts no build states back
    /// at the rules' defaults, the rest as it was.
    #[test]
    fn a_build_is_as_built() {
        let content = exe6_content();
        let builds = Builds::of(&content, "exe6").unwrap();
        let mut side = builds.new_build(&content, "gregar").unwrap();
        let before = side.clone();
        side.set_fact(&content, "hp", &[Fact::Value(Value::Int(600))]).unwrap();
        side.set_fact(&content, "sun", &[Fact::Value(Value::Bool(false))]).unwrap();
        assert!(builds.never_stated(&content, "hp") && !builds.never_stated(&content, "folder"));
        let mut changed = builds.as_built(&content, &mut side);
        changed.sort();
        assert_eq!(changed, ["hp", "sun"]);
        assert_eq!(side, before);
    }

    /// EXE4's overview (its own NaviCust and patch cards): a program at work
    /// is an ability's, a patch card's bug is counted with the NaviCust's
    /// and said by name and level, and its numbers are added.
    #[test]
    fn exe4s_overview_counts_its_cards_bugs() {
        let content = exe4_content();
        let builds = Builds::of(&content, "exe4").unwrap();
        let mut side = builds.new_build(&content, "bluemoon").unwrap();
        let undersht = ids::entry(&content, "exe4", "navicust_programs", "undersht").unwrap();
        let custom2 = ids::entry(&content, "exe4", "patch_cards", "017-custom2").unwrap();
        let entry = |h: EntryHandle| Fact::Value(Value::Def(Registry::Entry, h.0));
        let int = |n: i64| Fact::Value(Value::Int(n));
        // UnderSht on the command line (its two cells at (2, 2) and (2, 3)).
        let placed = Fact::Record(vec![
            ("program", entry(undersht)),
            ("color", Fact::Name("white")),
            ("x", int(2)),
            ("y", int(3)),
            ("rotation", int(0)),
            ("compressed", Fact::Value(Value::Bool(false))),
        ]);
        side.set_fact(&content, "navicust_programs", &[placed]).unwrap();
        // Custom2 (the custom level +2, and its custom bug once) in its slot, 0A.
        side.set_fact(&content, "patch_cards", &[Fact::Record(vec![("card", entry(custom2)), ("slot", int(0))])]).unwrap();
        let mut checked = Checked::of(&content, "exe4", &side);
        assert_eq!(checked.problems, Vec::new());
        let o = checked.overview(&content, &side).unwrap();
        assert_eq!(o.custom.added(), 2);
        assert_eq!(o.abilities, [Source::Entry(undersht)]);
        assert_eq!(o.bugs, [level("custom", 1)]);
        assert_eq!((o.tag_memory, o.lists.len()), (None, 0));
        // Two cards in one slot: said of the second, typed.
        side.set_fact(&content, "patch_cards", &[Fact::Record(vec![("card", entry(custom2)), ("slot", int(0))]), Fact::Record(vec![("card", entry(custom2)), ("slot", int(0))])]).unwrap();
        let checked = Checked::of(&content, "exe4", &side);
        let got: Vec<(Wrong, Option<&str>, Option<usize>)> = checked.problems.iter().map(|p| (p.what.clone(), p.field.as_deref(), p.entry)).collect();
        assert_eq!(got, [(Wrong::Twice, Some("patch_cards"), Some(1))]);
    }

    /// EXE5's overview: a program at work, and its patch cards' MB.
    #[test]
    fn exe5s_overview() {
        let content = exe5_content();
        let builds = Builds::of(&content, "exe5").unwrap();
        let mut side = builds.new_build(&content, "colonel").unwrap();
        let undersht = ids::entry(&content, "exe5", "navicust_programs", "undersht").unwrap();
        set_navicust(&content, &mut side, &[PlacedProgram { program: undersht, color: 0, x: 1, y: 3, rotation: 0, compressed: false }], 2);
        let mut checked = Checked::of(&content, "exe5", &side);
        assert_eq!(checked.problems, Vec::new());
        let o = checked.overview(&content, &side).unwrap();
        assert_eq!((&o.abilities, &o.bugs), (&vec![Source::Entry(undersht)], &Vec::new()));
        assert_eq!(o.budget("patch_cards").map(|b| b.count), Some(Count { used: 0, limit: 80 }));
        // A program off the board: said of its entry, typed.
        set_navicust(&content, &mut side, &[PlacedProgram { program: undersht, color: 0, x: 6, y: 3, rotation: 0, compressed: false }], 2);
        let checked = Checked::of(&content, "exe5", &side);
        assert!(checked.problems.iter().any(|p| (&p.what, p.field.as_deref(), p.entry) == (&Wrong::OffBoard, Some("navicust_programs"), Some(0))), "{:?}", checked.problems);
    }

    /// An EXE5 side with a party (EXE5 DS's party battle): its partners join
    /// the round with their PartyCust programs applied, the overview has each
    /// partner's gauge as a list of its entry and the switches a round
    /// allows; the side rides a lobby's bytes and a build's file whole; and a
    /// party the rules refuse is the build's problems, typed and of the field.
    #[test]
    fn exe5s_party() {
        use saito_battle::rules::Fact;
        use saito_content_api::{Registry, Value};
        let content = exe5_content();
        let builds = Builds::of(&content, "exe5").unwrap();
        let mut side = builds.new_build(&content, "protoman").unwrap();
        let navi = |name: &str| Fact::Value(Value::Def(Registry::Navi, ids::navi(&content, "exe5", name).unwrap().0));
        let program = |name: &str| Fact::Value(Value::Def(Registry::Entry, ids::entry(&content, "exe5", "partycust_programs", name).unwrap().0));
        let partner = |name: &str, programs: &[&str]| Fact::Record(vec![("navi", navi(name)), ("programs", Fact::List(programs.iter().map(|p| program(p)).collect()))]);
        side.set_fact(&content, "party", &[partner("protoman", &["p-hp-100", "p-spport"]), partner("toadman", &[])]).unwrap();
        let mut checked = Checked::of(&content, "exe5", &side);
        assert_eq!(checked.problems, Vec::new());
        assert_eq!(checked.members().len(), 3);
        // (P.HP+100 on ProtoMan's own maximum, which he enters at.)
        let mut bare = side.clone();
        bare.set_fact(&content, "party", &[partner("protoman", &[])]).unwrap();
        let base = Checked::of(&content, "exe5", &bare).members()[1].max_hp;
        assert_eq!((checked.members()[1].max_hp, checked.members()[1].hp), (base + 100, base + 100));
        let o = checked.overview(&content, &side).unwrap();
        assert_eq!(o.budget_of("party", 0).map(|b| b.count), Some(Count { used: 3, limit: 6 }));
        assert_eq!(o.budget_of("party", 1).map(|b| b.count), Some(Count { used: 0, limit: 8 }));
        assert_eq!(o.budget("party"), None);
        assert_eq!(o.switches, Some(3));
        // (ProtoMan's own chip's damage at the highest level, no P.Chp: nothing added.)
        assert!(matches!(&o.members[..], [(1, a), (2, _)] if a.len() == 1 && a[0].key == "chip_damage" && a[0].stat.added() == 0 && a[0].stat.value > 0), "{:?}", o.members);
        // (P.Chp+30 adds to it; the build's own navi, ProtoMan, has his at his story's level, member 0's.)
        let damage = |o: &Overview, m: usize| o.members.iter().find(|(e, _)| *e == m).map(|(_, s)| s[0].stat);
        let mut chp = side.clone();
        chp.set_fact(&content, "party", &[partner("protoman", &["p-chp-30"])]).unwrap();
        let o = Checked::of(&content, "exe5", &chp).overview(&content, &chp).unwrap();
        assert_eq!(damage(&o, 1).map(|s| s.added()), Some(30), "{:?}", o.members);
        let mut proto = builds.new_build(&content, "protoman").unwrap();
        builds.set_navi(&content, &mut proto, ids::navi(&content, "exe5", "protoman").unwrap()).unwrap();
        let o = Checked::of(&content, "exe5", &proto).overview(&content, &proto).unwrap();
        assert!(damage(&o, 0).is_some_and(|s| s.value > 0 && s.added() == 0), "{:?}", o.members);
        let o = checked.overview(&content, &side).unwrap();
        let b = o.budget_of("party", 0).unwrap();
        let hp_300 = ids::entry(&content, "exe5", "partycust_programs", "p-hp-300").unwrap();
        assert_eq!(b.refusal(&content, &side, hp_300), Some(EntryRefusal::Needs { needs: 5, free: 3 }));
        // Over the wire and in a build's file, whole.
        let bytes = crate::binary::side_bytes(&content, &side);
        assert_eq!(crate::binary::read_side(&content, &bytes).unwrap(), side);
        let toml = crate::file::side_toml(&content, "side", &side);
        assert!(toml.contains("party"), "{toml}");
        // A party the rules refuse: a navi twice, programs past the gauge.
        side.set_fact(&content, "party", &[partner("protoman", &["p-hp-300", "p-hp-300"]), partner("protoman", &[])]).unwrap();
        let checked = Checked::of(&content, "exe5", &side);
        let got: Vec<(Wrong, Option<&str>, Option<usize>)> = checked.problems.iter().map(|p| (p.what.clone(), p.field.as_deref(), p.entry)).collect();
        assert!(got.contains(&(Wrong::Budget(Count { used: 10, limit: 6 }), Some("party"), Some(0))), "{got:?}");
        assert!(got.iter().any(|(w, f, e)| *w == Wrong::Twice && *f == Some("party") && *e == Some(1)), "{got:?}");
    }

    /// EXE5's Soul Unison lasts 3 turns and the bonus the NaviCust's SoulT+1
    /// and the patch cards' SoulTm+ and SoulTm- leave in the stats (at most
    /// 9; under 0, 1: rules/souls/custom's `turns`). The overview has it as a
    /// stat of the rules' own, once, by the turns together, with what the
    /// build changes them by from the 3 (not SoulT+1 by itself, which says
    /// nothing of the cards); and each is the turns the battle gives a soul
    /// at OK: ProtoSoul given for a Sword.
    #[test]
    fn exe5s_soul_time_is_the_battles() {
        use saito_battle::custom::screen::{Phase, SPECIAL_SLOT};
        use saito_battle::input::PlayerTick;
        let content = exe5_content();
        let builds = Builds::of(&content, "exe5").unwrap();
        let mut plain = builds.new_build(&content, "protoman").unwrap();
        let sword = ids::chip(&content, "exe5", "sword").unwrap();
        let mut folder = plain.folder(&content);
        folder.chips = [Some(saito_battle::custom::FolderChip::new(sword, saito_battle::content::ChipCode(18))); FOLDER_SIZE];
        plain.set_folder(&content, &folder).unwrap();
        let soult = ids::entry(&content, "exe5", "navicust_programs", "soult-1").unwrap();
        let mut soul_t = plain.clone();
        set_navicust(&content, &mut soul_t, &[PlacedProgram { program: soult, color: 0, x: 1, y: 2, rotation: 0, compressed: false }], 2);
        let with = |side: &Side, cards: &str| {
            let mut side = side.clone();
            side.set_fact(&content, "patch_cards", &patch_cards(&content, "exe5", cards)).unwrap();
            side
        };
        // The overview's soul time: its one stat of the rules' own.
        let named = |side: &Side| {
            let mut checked = Checked::of(&content, "exe5", side);
            // (The Swords past the folder's 4 are all that is wrong: the round is played as set up.)
            assert!(checked.problems.iter().all(|p| p.field.as_deref() == Some("folder")), "{:?}", checked.problems);
            let o = checked.overview(&content, side).unwrap();
            assert!(!o.abilities.contains(&Source::Entry(soult)), "SoulT+1 by itself: {:?}", o.abilities);
            match &o.stats[..] {
                [NamedStat { key, stat }] if key == "soul_time" => *stat,
                other => panic!("{other:?}"),
            }
        };
        // The turns the battle gives ProtoSoul at OK, the first Sword given up for it.
        let given = |side: &Side| {
            let m = Match::empty(&content, "exe5").unwrap();
            let m = Match { sides: [side.clone(), plain.clone()], ..m };
            let mut b = saito_battle::Battle::new(m.round(&content, 0x5EED), content.clone());
            let choosing = |b: &saito_battle::Battle| b.custom.sides[0].screen.is_some_and(|s| s.phase == Phase::Choosing);
            let press = |b: &mut saito_battle::Battle, choice: saito_battle::ScreenChoice| {
                b.tick(&[PlayerTick::default().with_choice(Some(choice)), Default::default()], Default::default());
                for _ in 0..200 {
                    b.tick(&[PlayerTick::buttons(0), Default::default()], Default::default());
                    if choosing(b) {
                        return;
                    }
                }
                panic!("the screen stays out of choosing");
            };
            for _ in 0..400 {
                if choosing(&b) {
                    break;
                }
                b.tick(&[PlayerTick::buttons(0), Default::default()], Default::default());
            }
            press(&mut b, saito_battle::ScreenChoice::Pick(0));
            press(&mut b, saito_battle::ScreenChoice::Press(SPECIAL_SLOT));
            b.tick(&[PlayerTick::default().with_choice(Some(saito_battle::ScreenChoice::Ok)), Default::default()], Default::default());
            let (_, transform) = b.custom.sides[0].built.clone().expect("OK built the hand");
            assert_eq!(transform.form, ids::form(&content, "exe5", "protosoul"));
            transform.turns as i64
        };
        // Nothing, SoulT+1, MagicMan's SoulTm+2, Bass's SoulTm-2, LaserMan's
        // SoulTm-1, and together: the stat is the battle's turns, and what
        // the build added is what they are past the 3.
        for (soul_t_on, cards, turns) in [
            (false, "", 3),
            (true, "", 4),
            (false, "magicman", 5),
            (true, "magicman", 6),
            (false, "bass", 1),
            (true, "bass", 2),
            (true, "laserman", 3),
            (false, "laserman", 2),
        ] {
            let side = with(if soul_t_on { &soul_t } else { &plain }, cards);
            let stat = named(&side);
            assert_eq!((given(&side), stat.value, stat.added()), (turns, turns as i32, turns as i32 - 3), "SoulT+1 {soul_t_on}, cards {cards:?}");
        }
    }

    /// The stats of a game's rules' own are EXE5's soul time alone, of a
    /// navi with souls: an EXE4 or EXE6 build has none, and nor has an EXE5
    /// team navi (ProtoMan, who has no souls).
    #[test]
    fn soul_time_is_exe5s_with_souls() {
        for (content, game, version) in [(exe4_content(), "exe4", "redsun"), (exe5_content(), "exe5", "protoman"), (exe6_content(), "exe6", "gregar")] {
            let builds = Builds::of(&content, game).unwrap();
            let mut side = builds.new_build(&content, version).unwrap();
            let stats = |side: &Side| Checked::of(&content, game, side).overview(&content, side).unwrap().stats;
            if game == "exe5" {
                assert_eq!(stats(&side).iter().map(|s| s.key.as_str()).collect::<Vec<_>>(), ["soul_time"]);
                builds.set_navi(&content, &mut side, ids::navi(&content, "exe5", "protoman").unwrap()).unwrap();
            }
            assert_eq!(stats(&side), Vec::new(), "{game}");
        }
    }

    /// A patch card's body (its element) is a parameter on its card screen,
    /// but no number of the overview shows it: the overview lists it with the
    /// abilities, as the card's line, the later card's where two set it (its
    /// write is the one that holds), in EXE5 and EXE6.
    #[test]
    fn a_cards_body_is_listed() {
        for (content, game, version) in [(exe5_content(), "exe5", "colonel"), (exe6_content(), "exe6", "falzar")] {
            let mut clean = Builds::of(&content, game).unwrap().new_build(&content, version).unwrap();
            set_navicust(&content, &mut clean, &[], 2);
            let card = |name: &str| ids::entry(&content, game, "patch_cards", name).unwrap();
            let abilities = |cards: &str| {
                let mut side = clean.clone();
                side.set_fact(&content, "patch_cards", &patch_cards(&content, game, cards)).unwrap();
                Checked::of(&content, game, &side).overview(&content, &side).unwrap().abilities
            };
            let body = |name: &str, at: usize| Source::Effect(card(name), at);
            let (first, second) = if game == "exe5" { (("cloudy", 0), ("elecman", 1)) } else { (("octon", 1), ("kilplant", 0)) };
            assert!(abilities(first.0).contains(&body(first.0, first.1)), "{game}");
            let both = abilities(&format!("{}, {}", first.0, second.0));
            assert!(both.contains(&body(second.0, second.1)) && !both.contains(&body(first.0, first.1)), "{game}: {both:?}");
        }
    }

    /// EXE4's patch cards go in six slots, 0A to 0F, each card in its own:
    /// a card put in goes to its own slot in place of what was there, and a
    /// build with a card elsewhere (the seventh slot among them) has a typed
    /// problem, which a match's checks, as the game's reload, leave be.
    #[test]
    fn exe4s_cards_go_in_their_own_slots() {
        let content = exe4_content();
        let builds = Builds::of(&content, "exe4").unwrap();
        let slots = builds.slots.clone().unwrap();
        assert_eq!((slots.field.as_str(), slots.names.join(" ")), ("patch_cards", "0A 0B 0C 0D 0E 0F".to_string()));
        assert!(Builds::of(&exe5_content(), "exe5").unwrap().slots.is_none() && Builds::of(&exe6_content(), "exe6").unwrap().slots.is_none());
        // Every card states its slot, one of the six; the cards of slot 0A
        // and one of another.
        let cards = content.defs.entries_of("patch_cards");
        assert!(cards.iter().all(|&c| slots.own(&content, c).is_some_and(|s| s < 6)));
        let custom2 = ids::entry(&content, "exe4", "patch_cards", "017-custom2").unwrap();
        assert_eq!((slots.own(&content, custom2), slots.name(0)), (Some(0), Some("0A")));
        let another_0a = cards.iter().copied().find(|&c| c != custom2 && slots.own(&content, c) == Some(0)).unwrap();
        let elsewhere = cards.iter().copied().find(|&c| slots.own(&content, c) == Some(4)).unwrap();
        let mut side = builds.new_build(&content, "redsun").unwrap();
        assert_eq!(slots.held(&content, &side), vec![None; 6]);
        assert_eq!(slots.put(&content, &mut side, custom2), Ok(0));
        assert_eq!(slots.put(&content, &mut side, elsewhere), Ok(4));
        assert_eq!(slots.held(&content, &side), [Some(custom2), None, None, None, Some(elsewhere), None]);
        assert_eq!(Checked::of(&content, "exe4", &side).problems, Vec::new());
        // Another card of 0A takes Custom2's place; a slot is emptied.
        assert_eq!(slots.put(&content, &mut side, another_0a), Ok(0));
        assert_eq!(slots.held(&content, &side), [Some(another_0a), None, None, None, Some(elsewhere), None]);
        slots.clear(&content, &mut side, 4).unwrap();
        assert_eq!(slots.held(&content, &side), [Some(another_0a), None, None, None, None, None]);
        // A card out of its slot (a file's): a build's problem, with the
        // card, the slot it is in and its own; the seventh slot too. A
        // match's checks say nothing of either.
        let entry = |h: EntryHandle| Fact::Value(Value::Def(Registry::Entry, h.0));
        let stated = |side: &mut Side, at: i64| side.set_fact(&content, "patch_cards", &[Fact::Record(vec![("card", entry(custom2)), ("slot", Fact::Value(Value::Int(at)))])]).unwrap();
        for at in [3, 6] {
            stated(&mut side, at);
            let checked = Checked::of(&content, "exe4", &side);
            let got: Vec<(&Wrong, Option<&str>, Option<usize>)> = checked.problems.iter().map(|p| (&p.what, p.field.as_deref(), p.entry)).collect();
            assert_eq!(got, [(&Wrong::Slot { entry: custom2, slot: at as u32, own: 0 }, Some("patch_cards"), Some(0))], "slot {at}");
            assert!(!checked.ready());
            let m = Match { sides: [side.clone(), side.clone()], ..Match::empty(&content, "exe4").unwrap() };
            assert_eq!(check::problems(&content, &m), Vec::new(), "slot {at}: the reload runs a card in any of its seven slots");
        }
        // (A card of slot 0A as the held slots show it out of place: slot 3 holds it.)
        stated(&mut side, 3);
        assert_eq!(slots.held(&content, &side)[3], Some(custom2));
        // Put in, it goes back to its own.
        assert_eq!(slots.put(&content, &mut side, custom2), Ok(0));
        assert_eq!(Checked::of(&content, "exe4", &side).problems, Vec::new());
        // An eighth slot is no slot of a save's: any side's problem.
        stated(&mut side, 7);
        let checked = Checked::of(&content, "exe4", &side);
        assert_eq!(checked.problems.iter().map(|p| &p.what).collect::<Vec<_>>(), [&Wrong::Range { value: 7, least: 0, most: 6 }]);
    }

    /// A NaviCust bug and the patch card effect whose name it has are the
    /// same bug by what each writes: in EXE6, a build whose NaviCust brings
    /// the bug and a build with a card whose one bug effect is of that kind
    /// have the same bug stats changed (the NaviCust's HP bug changes two,
    /// one for each of its two names), and each is listed under the one
    /// name. Where they are listed alike, at the same level, the stats hold
    /// the same values; and a card that writes what no level of the bug does
    /// (DustMan's trail, KnightMan's blank shots) has an amount.
    #[test]
    fn a_bug_and_its_cards_effect_write_the_same_stat() {
        let content = exe6_content();
        let builds = Builds::of(&content, "exe6").unwrap();
        let clean = builds.new_build(&content, "gregar").unwrap();
        let stats = |side: &Side| *Checked::of(&content, "exe6", side).stats().unwrap();
        // The engine's bug stats, by name.
        let bug_stats = |s: &NaviStats| {
            let b = &s.bugs;
            [
                ("auto_step", b.auto_step as u32),
                ("panel_trail_kind", b.panel_trail_kind as u32),
                ("panel_trail_level", b.panel_trail_level as u32),
                ("buster_blanks", b.buster_blanks as u32),
                ("buster_charged", b.buster_charged as u32),
                ("hit_status", b.hit_status as u32),
                ("hp_drain", b.hp_drain as u32),
                ("custom_drain", b.custom_drain as u32),
                ("battle_start", b.battle_start as u32),
                ("emotion", b.emotion as u32),
                ("processing", b.processing as u32),
                ("starting_damage", b.starting_damage as u32),
                ("custom_damage", b.custom_damage as u32),
                ("hand_shrink_turn", b.hand_shrink_turn as u32),
            ]
        };
        let base = bug_stats(&stats(&clean));
        let changed = |side: &Side| -> Vec<&'static str> { bug_stats(&stats(side)).iter().zip(&base).filter(|(now, was)| now.1 != was.1).map(|(now, _)| now.0).collect() };
        let program = |name: &str| ids::entry(&content, "exe6", "navicust_programs", name).unwrap();
        // (The bug's name, a program placed so that the NaviCust brings it, a
        // card whose one bug effect is of the bug's kind, and the stats both
        // write.)
        for (key, placed, card, same) in [
            ("step_bug", ("undersht", 1, 2), "beastman", vec!["processing"]),
            ("emotion_bug", ("humor", 2, 5), "volcano", vec!["emotion"]),
            ("panel_trail.crack", ("flotshoe", 2, 5), "dustman", vec!["panel_trail_kind", "panel_trail_level"]),
            ("buster_blanks", ("attack-1", 5, 4), "knigtman", vec!["buster_blanks", "buster_charged"]),
            ("hp_drain", ("hp-100", 3, 4), "eraseman", vec!["hp_drain"]),
            ("hit_status.hp_bug", ("hp-100", 3, 4), "cragger", vec!["hit_status"]),
        ] {
            let mut by_navicust = clean.clone();
            set_navicust(&content, &mut by_navicust, &[PlacedProgram { program: program(placed.0), color: 0, x: placed.1, y: placed.2, rotation: 0, compressed: false }], 2);
            let mut by_card = clean.clone();
            by_card.set_fact(&content, "patch_cards", &patch_cards(&content, "exe6", card)).unwrap();
            let listed = |side: &Side| -> Vec<Bug> {
                let mut checked = Checked::of(&content, "exe6", side);
                assert_eq!(checked.problems, Vec::new(), "{key}");
                checked.overview(&content, side).unwrap().bugs.into_iter().filter(|b| matches!(b, Bug::Named { key: k, .. } if k == key)).collect()
            };
            let (of_navicust, of_card) = (listed(&by_navicust), listed(&by_card));
            assert_eq!((of_navicust.len(), of_card.len()), (1, 1), "{key}: the program placed and {card} each bring it, under the one name");
            let (wrote, card_wrote) = (changed(&by_navicust), changed(&by_card));
            assert_eq!(card_wrote, same, "{key}: {card}'s bug effect");
            if key == "hp_drain" || key == "hit_status.hp_bug" {
                assert_eq!(wrote, ["hit_status", "hp_drain"], "the HP bug is both");
            } else {
                assert_eq!(wrote, same, "{key}");
            }
            // (A bug that is only on or off is listed at the NaviCust's
            // count's level, whatever it is: the same stat at any.)
            let values = |side: &Side| -> Vec<u32> { bug_stats(&stats(side)).iter().filter(|(stat, _)| same.contains(stat)).map(|(_, value)| *value).collect() };
            let amount = matches!(of_card[0], Bug::Named { extent: Extent::Amount { .. }, .. });
            assert!(of_navicust != of_card || values(&by_navicust) == values(&by_card), "{key}: {of_navicust:?} twice, of other values");
            assert!(!amount || values(&by_navicust) != values(&by_card), "{key}: {of_card:?} writes what {of_navicust:?} does");
            assert_eq!(amount, ["panel_trail.crack", "buster_blanks"].contains(&key), "{key}: {of_card:?}");
        }
    }

    /// A side's number fact.
    fn number(content: &Content, side: &Side, fact: &str) -> Option<i64> {
        match side.facts.get(content, fact) {
            Some(Stated::Number(n)) => Some(n),
            _ => None,
        }
    }

    /// EXE5's and EXE4's light or dark MegaMan: one choice of two presets,
    /// light first, each the light/dark value and the base HP together (as
    /// reference saves have them). A new build is light; a dark one is ready
    /// too, with its 997 HP in the round's stats and the overview, and
    /// starts the round with another face. EXE6 has no such choice.
    #[test]
    fn megaman_is_light_or_dark() {
        // (The game, light's and dark's value and HP.)
        for (content, game, light, dark) in [(exe5_content(), "exe5", (1000, 1000), (0, 997)), (exe4_content(), "exe4", (1000, 1000), (460, 997))] {
            let builds = Builds::of(&content, game).unwrap();
            assert_eq!(builds.choices.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["light_dark"], "{game}");
            assert_eq!(builds.choices[0].presets.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["light", "dark"], "{game}");
            let mut side = builds.new_build(&content, &builds.groups[0].id.clone()).unwrap();
            let facts = |side: &Side| (number(&content, side, "karma").unwrap(), number(&content, side, "hp").unwrap());
            let on = |side: &Side| builds.preset_of(&content, side, "light_dark").map(|p| p.id.clone());
            assert_eq!((on(&side).as_deref(), facts(&side)), (Some("light"), light), "{game}");
            assert_eq!(builds.choices_of(&content, &side).len(), 1);
            assert!(!builds.never_stated(&content, "hp") && !builds.never_stated(&content, "karma"), "{game}: the choice states them");
            let light_face = Checked::of(&content, game, &side).face();
            builds.take_preset(&content, &mut side, "light_dark", "dark").unwrap();
            assert_eq!((on(&side).as_deref(), facts(&side)), (Some("dark"), dark), "{game}");
            // As built, a dark build stays dark: nothing to mend.
            assert_eq!(builds.as_built(&content, &mut side), Vec::<String>::new(), "{game}");
            let mut checked = Checked::of(&content, game, &side);
            assert_eq!(checked.problems, Vec::new(), "{game}");
            assert_eq!(checked.stats().map(|s| (s.max_base_hp, s.max_hp, s.hp)), Some((997, 997, 997)), "{game}");
            let o = checked.overview(&content, &side).unwrap();
            assert_eq!(o.hp, Stat { base: 997, value: 997 }, "{game}");
            let dark_face = checked.face();
            assert!(matches!((&light_face, &dark_face), (Some(Face::Form(..)), Some(Face::Form(..)))), "{game}: {light_face:?}, {dark_face:?}");
            assert_ne!(light_face, dark_face, "{game}: a dark MegaMan starts with his dark face");
            // The folder's rules are the same for both: a dark build's new
            // folder is as legal as a light one's.
            assert_eq!(checked.folder_view(&content, &side.folder(&content)).unwrap().problems, Vec::new());
            builds.take_preset(&content, &mut side, "light_dark", "light").unwrap();
            assert_eq!(facts(&side), light, "{game}");
            assert!(builds.take_preset(&content, &mut side, "light_dark", "grey").unwrap_err().contains("no preset"));
            assert!(builds.take_preset(&content, &mut side, "mood", "light").unwrap_err().contains("no choice"));
        }
        let six = exe6_content();
        let builds = Builds::of(&six, "exe6").unwrap();
        let side = builds.new_build(&six, "gregar").unwrap();
        assert!(builds.choices.is_empty() && builds.preset_of(&six, &side, "light_dark").is_none());
        assert!(matches!(Checked::of(&six, "exe6", &side).face(), Some(Face::Form(..))));
    }

    #[test]
    fn battle_preview_returns_body_and_overlays_for_exe456() {
        for (content, game, group) in [(exe4_content(), "exe4", "redsun"), (exe5_content(), "exe5", "protoman")] {
            let builds = Builds::of(&content, game).unwrap();
            let mut side = builds.new_build(&content, group).unwrap();
            let light = Checked::of(&content, game, &side).battle_preview().expect(game);
            builds.take_preset(&content, &mut side, "light_dark", "dark").unwrap();
            let dark = Checked::of(&content, game, &side).battle_preview().expect(game);
            assert_eq!(light.body.sprite, dark.body.sprite, "{game}");
            assert_ne!(light.body.palette, dark.body.palette, "{game}: dark MegaMan uses dark battle palette");
        }
        // EXE5 Colonel wears his cape overlay; EXE6 HeatMan wears his flame overlay.
        let five = exe5_content();
        let builds5 = Builds::of(&five, "exe5").unwrap();
        let mut colonel = builds5.new_build(&five, "colonel").unwrap();
        let colonel_h = five.defs.navi_by_key("colonel").unwrap();
        builds5.set_navi(&five, &mut colonel, colonel_h).unwrap();
        let col_preview = Checked::of(&five, "exe5", &colonel).battle_preview().unwrap();
        assert!(!col_preview.overlays.is_empty(), "EXE5 Colonel battle preview should include cape overlay");

        let six = exe6_content();
        let builds6 = Builds::of(&six, "exe6").unwrap();
        let mut heatman = builds6.new_build(&six, "gregar").unwrap();
        let heatman_h = six.defs.navi_by_key("heatman").unwrap();
        builds6.set_navi(&six, &mut heatman, heatman_h).unwrap();
        let heat_preview = Checked::of(&six, "exe6", &heatman).battle_preview().unwrap();
        assert!(!heat_preview.overlays.is_empty(), "EXE6 HeatMan battle preview should include flame overlay");
    }

    /// A build read from a file or made from a save whose light/dark value
    /// is neither preset's takes the preset on its side of the game's line
    /// (EXE5's 470, EXE4's 500), preserving any valid custom base HP for that
    /// preset (1..=1000 for Light, 1..=997 for Dark) while falling back to the
    /// preset's default HP when out of range (e.g. 0 or 1000 on Dark).
    #[test]
    fn a_value_between_takes_its_side_of_the_line() {
        for (content, game, line, dark) in [(exe5_content(), "exe5", 470, (0, 997)), (exe4_content(), "exe4", 500, (460, 997))] {
            let builds = Builds::of(&content, game).unwrap();
            let new = builds.new_build(&content, &builds.groups[1].id.clone()).unwrap();
            let settled = |value: i64| {
                let mut side = new.clone();
                side.set_fact(&content, "karma", &[Fact::Value(Value::Int(value))]).unwrap();
                let on = builds.preset_of(&content, &side, "light_dark").map(|p| p.id.clone());
                let taken = builds.settle(&content, &mut side);
                (on, taken, number(&content, &side, "karma").unwrap(), number(&content, &side, "hp").unwrap())
            };
            let took = |preset: &str, was: i64| vec![Taken { choice: "light_dark".into(), preset: preset.into(), was: Some(was) }];
            assert_eq!(settled(line - 1), (Some("dark".into()), took("dark", line - 1), dark.0, dark.1), "{game}");
            assert_eq!(settled(line), (Some("light".into()), took("light", line), 1000, 1000), "{game}");
            assert_eq!(settled(100), (Some("dark".into()), took("dark", 100), dark.0, dark.1), "{game}");
            // A preset's own value: nothing to take.
            assert_eq!(settled(1000), (Some("light".into()), Vec::new(), 1000, 1000), "{game}");
            // A dark value with a light HP (1000 > 997) settles to the dark preset's 997.
            let mut mixed = new.clone();
            mixed.set_fact(&content, "karma", &[Fact::Value(Value::Int(dark.0))]).unwrap();
            assert_eq!(builds.settle(&content, &mut mixed), took("dark", dark.0), "{game}");
            assert_eq!(number(&content, &mixed, "hp"), Some(dark.1), "{game}");
            // An invalid HP (0, e.g. from an empty save) falls back to the preset's default HP.
            let mut invalid_hp = new.clone();
            invalid_hp.set_fact(&content, "karma", &[Fact::Value(Value::Int(dark.0))]).unwrap();
            invalid_hp.set_fact(&content, "hp", &[Fact::Value(Value::Int(0))]).unwrap();
            assert_eq!(builds.settle(&content, &mut invalid_hp), took("dark", dark.0), "{game}");
            assert_eq!(number(&content, &invalid_hp, "hp"), Some(dark.1), "{game}");
            // A side nothing was chosen for (the rules' default, a fresh
            // save's 500) is light's, and as built it is the light preset.
            let mut fresh = Side::fresh(&content, game).unwrap();
            let mut changed = builds.as_built(&content, &mut fresh);
            changed.sort();
            assert_eq!((changed, number(&content, &fresh, "karma")), (vec!["karma".to_string()], Some(1000)), "{game}");
        }
    }

    /// EXE4 and EXE5 MegaMan builds allow customizing base HP in 1..=1000 for
    /// Light and 1..=997 for Dark (reaching Dark requires at least 3 dark chips);
    /// custom HP survives `as_built`/`settle` and Light/Dark preset switches
    /// (clamped to 997 when switching to Dark), while EXE5 team navis and EXE6
    /// do not offer custom base HP.
    #[test]
    fn base_hp_can_be_customized_for_exe4_and_exe5_megaman() {
        for (content, game) in [(exe4_content(), "exe4"), (exe5_content(), "exe5")] {
            let builds = Builds::of(&content, game).unwrap();
            let mut side = builds.new_build(&content, &builds.groups[0].id.clone()).unwrap();
            assert_eq!(builds.base_hp_range(&content, &side), Some((1, 1000)), "{game}");
            assert_eq!(builds.base_hp(&content, &side), Some(1000), "{game}");
            assert!(builds.set_base_hp(&content, &mut side, 0).is_err(), "{game}");
            assert!(builds.set_base_hp(&content, &mut side, 1001).is_err(), "{game}");

            for hp in [1u16, 500, 760, 999, 1000] {
                builds.set_base_hp(&content, &mut side, hp).unwrap();
                assert_eq!(builds.base_hp(&content, &side), Some(hp), "{game}");
                assert_eq!(builds.as_built(&content, &mut side), Vec::<String>::new(), "{game}");
                let checked = Checked::of(&content, game, &side);
                assert_eq!(checked.problems, Vec::new(), "{game} hp={hp}");
                assert_eq!(checked.stats().map(|s| s.max_base_hp), Some(hp), "{game} hp={hp}");
            }

            // Light 999 -> switching to Dark clamps custom HP to Dark's max 997.
            builds.set_base_hp(&content, &mut side, 999).unwrap();
            builds.take_preset(&content, &mut side, "light_dark", "dark").unwrap();
            assert_eq!(builds.base_hp_range(&content, &side), Some((1, 997)), "{game}");
            assert_eq!(builds.base_hp(&content, &side), Some(997), "{game}");
            assert!(builds.set_base_hp(&content, &mut side, 998).is_err(), "{game} dark hp=998");
            assert!(builds.set_base_hp(&content, &mut side, 1000).is_err(), "{game} dark hp=1000");

            // Custom HP <= 997 is preserved across Light <-> Dark preset switches.
            builds.set_base_hp(&content, &mut side, 620).unwrap();
            builds.take_preset(&content, &mut side, "light_dark", "light").unwrap();
            assert_eq!(builds.base_hp(&content, &side), Some(620), "{game}");
            builds.take_preset(&content, &mut side, "light_dark", "dark").unwrap();
            assert_eq!(builds.base_hp(&content, &side), Some(620), "{game}");

            // Validation rejects out-of-range HP directly on the side (including 998 on Dark).
            let mut bad = side.clone();
            bad.set_fact(&content, "hp", &[Fact::Value(Value::Int(0))]).unwrap();
            assert!(Checked::of(&content, game, &bad).problems.iter().any(|p| p.field.as_deref() == Some("hp")), "{game} hp=0");
            bad.set_fact(&content, "hp", &[Fact::Value(Value::Int(998))]).unwrap();
            assert!(Checked::of(&content, game, &bad).problems.iter().any(|p| p.field.as_deref() == Some("hp")), "{game} dark hp=998");
            builds.take_preset(&content, &mut bad, "light_dark", "light").unwrap();
            bad.set_fact(&content, "hp", &[Fact::Value(Value::Int(1001))]).unwrap();
            assert!(Checked::of(&content, game, &bad).problems.iter().any(|p| p.field.as_deref() == Some("hp")), "{game} light hp=1001");
        }

        // EXE5 team navi has no customizable base HP.
        let five = exe5_content();
        let builds = Builds::of(&five, "exe5").unwrap();
        let mut team = builds.new_build(&five, "protoman").unwrap();
        builds.set_navi(&five, &mut team, ids::navi(&five, "exe5", "protoman").unwrap()).unwrap();
        assert_eq!(builds.base_hp_range(&five, &team), None);
        assert!(builds.set_base_hp(&five, &mut team, 500).is_err());

        // EXE6 has no customizable base HP.
        let six = exe6_content();
        let builds = Builds::of(&six, "exe6").unwrap();
        let mut side = builds.new_build(&six, "gregar").unwrap();
        assert_eq!(builds.base_hp_range(&six, &side), None);
        assert!(builds.set_base_hp(&six, &mut side, 500).is_err());
    }

    /// The choice is MegaMan's alone: a build of an EXE5 team navi has no
    /// light or dark (its light/dark value and its base HP the rules'
    /// defaults: a team navi's are its own block's and its story's), is
    /// ready, and is neither preset's; back on MegaMan it is light again.
    #[test]
    fn a_team_navi_is_neither_light_nor_dark() {
        let content = exe5_content();
        let builds = Builds::of(&content, "exe5").unwrap();
        let megaman = crate::first_navi(&content, "exe5").unwrap();
        let protoman = ids::navi(&content, "exe5", "protoman").unwrap();
        let mut side = builds.new_build(&content, "protoman").unwrap();
        builds.take_preset(&content, &mut side, "light_dark", "dark").unwrap();
        builds.set_navi(&content, &mut side, protoman).unwrap();
        assert_eq!(side.navi(&content), protoman);
        assert!(builds.choices_of(&content, &side).is_empty() && builds.preset_of(&content, &side, "light_dark").is_none());
        assert!(side.facts.is_default(&content, "karma") && side.facts.is_default(&content, "hp"));
        assert!(builds.take_preset(&content, &mut side, "light_dark", "dark").unwrap_err().contains("no choice of the side's navi"));
        assert_eq!(side.level(&content), crate::play_level(&content, protoman));
        // (Its souls stay: they are the save's.)
        assert_eq!(builds.chosen_forms(&content, &side, "souls").len(), 6);
        let mut checked = Checked::of(&content, "exe5", &side);
        assert_eq!(checked.problems, Vec::new());
        assert_eq!(checked.face(), Some(Face::Navi(protoman)));
        let o = checked.overview(&content, &side).unwrap();
        assert_eq!(o.hp.added(), 0);
        assert_eq!(builds.settle(&content, &mut side), Vec::new(), "nothing of the choice to settle");
        builds.set_navi(&content, &mut side, megaman).unwrap();
        assert_eq!(builds.preset_of(&content, &side, "light_dark").map(|p| p.id.as_str()), Some("light"));
        assert_eq!((number(&content, &side, "karma"), number(&content, &side, "hp")), (Some(1000), Some(1000)));
        // EXE6: a link navi's build has no Crosses, and MegaMan's has his
        // version's five again.
        let six = exe6_content();
        let builds = Builds::of(&six, "exe6").unwrap();
        let mut side = builds.new_build(&six, "falzar").unwrap();
        builds.set_navi(&six, &mut side, ids::navi(&six, "exe6", "elecman").unwrap()).unwrap();
        assert!(side.facts.form_list(&six).is_empty());
        assert_eq!(Checked::of(&six, "exe6", &side).problems, Vec::new());
        builds.set_navi(&six, &mut side, crate::first_navi(&six, "exe6").unwrap()).unwrap();
        assert_eq!(side.facts.form_list(&six).len(), 5);
        // What a build has installed stays through a change of navi, and the
        // rules refuse a NaviCust on a navi that compiles none: a screen that
        // keeps MegaMan's programs for a link navi's build keeps them aside,
        // or the build isn't ready. (Patch cards kept do nothing, and are
        // nothing wrong.)
        let undersht = ids::entry(&six, "exe6", "navicust_programs", "undersht").unwrap();
        set_navicust(&six, &mut side, &[PlacedProgram { program: undersht, color: 0, x: 1, y: 3, rotation: 0, compressed: false }], 2);
        side.set_fact(&six, "patch_cards", &patch_cards(&six, "exe6", "canodumb")).unwrap();
        builds.set_navi(&six, &mut side, ids::navi(&six, "exe6", "elecman").unwrap()).unwrap();
        let checked = Checked::of(&six, "exe6", &side);
        let got: Vec<(&Wrong, Option<&str>)> = checked.problems.iter().map(|p| (&p.what, p.field.as_deref())).collect();
        assert_eq!(got, [(&Wrong::NotTaken, Some("navicust_programs"))]);
    }

    /// EXE3 MegaMan switches Style Change type and element via `Builds::choices`:
    /// Normal Style hides `style_element` and keeps it `null`; switching to any
    /// Style Change offers `style_element` (defaulting to `heat` from `null`,
    /// preserving an already-chosen element across style changes) and updates
    /// starting stats, element, and sprite preview `(anim, palette)`.
    #[test]
    fn exe3_megaman_style_choices() {
        let content = crate::testing::exe3_content();
        let builds = Builds::of(&content, "exe3").unwrap();
        assert_eq!(builds.choices.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["style_type", "style_element"]);

        let mut side = builds.new_build(&content, "white").unwrap();
        let variant = |side: &Side, fact: &str| match side.facts.get(&content, fact) {
            Some(Stated::Variant(v)) => v,
            other => panic!("{fact}: {other:?}"),
        };

        // Normal Style starts with null element and hides the element selector.
        assert_eq!(variant(&side, "style_type").as_deref(), Some("normal"));
        assert_eq!(variant(&side, "style_element").as_deref(), Some("null"));
        assert_eq!(builds.choices_of(&content, &side).iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["style_type"]);
        assert_eq!(builds.preset_of(&content, &side, "style_type").map(|p| p.id.as_str()), Some("normal"));
        assert!(builds.preset_of(&content, &side, "style_element").is_none());
        let checked = Checked::of(&content, "exe3", &side);
        assert_eq!(checked.problems, Vec::new());
        assert_eq!(checked.stats().map(|s| s.element), Some(0));
        assert!(matches!(checked.face(), Some(Face::Sprite(_, 0, 0))), "{:?}", checked.face());

        // Switching from Normal to Guts exposes style_element and defaults it to heat.
        builds.take_preset(&content, &mut side, "style_type", "guts").unwrap();
        assert_eq!(variant(&side, "style_type").as_deref(), Some("guts"));
        assert_eq!(variant(&side, "style_element").as_deref(), Some("heat"));
        assert_eq!(builds.choices_of(&content, &side).iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["style_type", "style_element"]);
        let checked = Checked::of(&content, "exe3", &side);
        assert_eq!(checked.problems, Vec::new());
        // EXE3 Guts Style (A6BE 0x0804735E) grants 2x buster damage + Guts Machine Gun, NOT innate SuperArmor.
        assert_eq!(checked.stats().map(|s| (s.element, s.super_armor)), Some((1, false)));
        assert!(matches!(checked.face(), Some(Face::Sprite(_, 1, 6))), "{:?}", checked.face());

        // Changing element updates stats.element and palette; changing style preserves the element.
        builds.take_preset(&content, &mut side, "style_element", "aqua").unwrap();
        assert_eq!(variant(&side, "style_element").as_deref(), Some("aqua"));
        builds.take_preset(&content, &mut side, "style_type", "custom").unwrap();
        assert_eq!(variant(&side, "style_type").as_deref(), Some("custom"));
        assert_eq!(variant(&side, "style_element").as_deref(), Some("aqua"));
        let checked = Checked::of(&content, "exe3", &side);
        assert_eq!(checked.problems, Vec::new());
        assert_eq!(checked.stats().map(|s| (s.element, s.custom_level)), Some((2, 6)));
        assert!(matches!(checked.face(), Some(Face::Sprite(_, 2, 9))), "{:?}", checked.face());
        assert_eq!(builds.as_built(&content, &mut side), Vec::<String>::new());

        // Team Style bumps Mega chip limit to 6 while preserving Aqua element.
        builds.take_preset(&content, &mut side, "style_type", "team").unwrap();
        let checked = Checked::of(&content, "exe3", &side);
        assert_eq!(checked.stats().map(|s| (s.element, s.mega_level)), Some((2, 6)));

        // Switching back to Normal resets style_element to null and hides the element selector.
        builds.take_preset(&content, &mut side, "style_type", "normal").unwrap();
        assert_eq!(variant(&side, "style_type").as_deref(), Some("normal"));
        assert_eq!(variant(&side, "style_element").as_deref(), Some("null"));
        assert_eq!(builds.choices_of(&content, &side).iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["style_type"]);
        assert!(matches!(Checked::of(&content, "exe3", &side).face(), Some(Face::Sprite(_, 0, 0))));
    }

    /// EXE3 Style battle behavior:
    /// - Bug Style previews use the exact element palette (6/9/3/12) on animation 7.
    /// - Elemental Styles keep their body element and elemental charged shot (Heat Flamethrower,
    ///   Aqua Bubbler, Elec ZapRing, Wood Twister) after player spawn and weapon load.
    /// - Guts Style triggers Guts Machine Gun on 5 rapid B presses.
    #[test]
    fn exe3_style_element_charged_shots_and_guts_machine_gun() {
        use saito_battle::battle::TickEvents;
        use saito_battle::input::{PlayerTick, ScreenChoice, keys};
        use saito_battle::kinds::player::running_content_action;

        let content = crate::testing::exe3_content();
        let builds = Builds::of(&content, "exe3").unwrap();

        let make_side = |style: &str, elem: Option<&str>| {
            let mut side = builds.new_build(&content, "white").unwrap();
            builds.take_preset(&content, &mut side, "style_type", style).unwrap();
            if let Some(el) = elem {
                builds.take_preset(&content, &mut side, "style_element", el).unwrap();
            }
            side
        };

        // 1. Bug Style shows each element's palette on idle anim 7 and preserves its element.
        for (elem, expected_pal, expected_elem) in [("heat", 6u8, 1u8), ("aqua", 9, 2), ("elec", 3, 3), ("wood", 12, 4)] {
            let side = make_side("bug", Some(elem));
            let checked = Checked::of(&content, "exe3", &side);
            assert_eq!(checked.problems, Vec::new(), "bug/{elem}");
            assert!(
                matches!(checked.face(), Some(Face::Sprite(_, 7, p)) if p == expected_pal),
                "bug/{elem}: {:?}",
                checked.face()
            );
            assert_eq!(checked.stats().map(|s| s.element), Some(expected_elem), "bug/{elem} stats.element");
        }

        let start_fight = |s0: &Side, s1: &Side| -> Battle {
            let m = Match { sides: [s0.clone(), s1.clone()], ..Match::empty(&content, "exe3").unwrap() };
            let mut b = Battle::new(m.round(&content, 1), content.clone());
            let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
            let idle = PlayerTick::default();
            let mut entered = false;
            for _ in 0..400 {
                let tick_in = [ok.clone(), ok.clone()];
                b.tick(&tick_in, TickEvents::default());
                if !b.paused && b.round.battle_time > 15 {
                    b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                    entered = true;
                    break;
                }
            }
            assert!(entered, "failed to reach active fight phase");
            b
        };

        // 2. Elemental Styles fire their elemental charged shots (not plain CS) and keep their body element.
        let normal = make_side("normal", None);
        for (elem, expected_elem, expected_weapon, expected_action) in [
            ("heat", 1u8, "megaman/charged-shot/heat", "megaman/charged-shot/heat-action"),
            ("aqua", 2u8, "megaman/charged-shot/aqua", "megaman/charged-shot/aqua-action"),
            ("elec", 3u8, "megaman/charged-shot/elec", "megaman/charged-shot/elec-action"),
            ("wood", 4u8, "megaman/charged-shot/wood", "megaman/charged-shot/wood-action"),
        ] {
            let styled = make_side("custom", Some(elem));
            let mut b = start_fight(&styled, &normal);
            let p0 = b.player(0).unwrap();
            assert_eq!(b.objects.get(p0).element, expected_elem, "{elem} body element");
            let ai_id = b.objects.get(p0).actor.unwrap();
            let cs_handle = b.actors.get(ai_id).charge_shot.expect("charge_shot weapon");
            assert_eq!(content.defs.weapon(cs_handle).key, expected_weapon, "{elem} charge_shot weapon");

            // Hold B until full charge (320 ticks covers Elec's 311-tick ROM Charge Lv 1), then release B!
            let hold_b = [PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()];
            for _ in 0..320 {
                b.tick(&hold_b, TickEvents::default());
            }
            let release = [PlayerTick::default(), PlayerTick::default()];
            let mut saw_action = false;
            for _ in 0..10 {
                b.tick(&release, TickEvents::default());
                if let Some(act) = running_content_action(&b, p0)
                    && content.defs.action(act).key == expected_action
                {
                    saw_action = true;
                    break;
                }
            }
            assert!(saw_action, "{elem}: expected charged shot action {expected_action}");
            // Step forward so the elemental charged shot resolves completely without Luau errors,
            // and verify swapped arm attachments never overlap (at most 1 active attachment at once).
            for _ in 0..60 {
                b.tick(&release, TickEvents::default());
                let mut attachments = 0usize;
                for slot in 0..b.objects.capacity(saito_battle::object::Pool::Attack) {
                    let r = saito_battle::object::ObjectRef { pool: saito_battle::object::Pool::Attack, slot };
                    if b.objects.is_allocated(r) && b.local_kind_key(r) == "attachment" {
                        attachments += 1;
                        if elem == "wood" {
                            assert_eq!(
                                b.objects.sprite(r).look.palette,
                                0,
                                "wood twister-arm (0c-19) should use blue palette 0"
                            );
                        }
                    }
                }
                assert!(attachments <= 1, "{elem}: overlapping arm attachments ({attachments} active)");
            }
        }

        // 3. Guts Style: mashing B 5 times rapidly triggers Guts Machine Gun, fires 6 rapid shots,
        // and the final 6th shot inflicts mercy invulnerability flash (A6BE 0x080D5CE4 row 0x0F: hit_mod=3).
        let guts = make_side("guts", Some("heat"));
        let mut b = start_fight(&guts, &normal);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        assert_eq!(b.objects.get(p0).panel.y, b.objects.get(p1).panel.y);
        let hp_before = b.objects.get(p1).hp;

        let press_b = [PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()];
        let release = [PlayerTick::default(), PlayerTick::default()];
        let mut saw_machine_gun = false;
        let mut saw_flash = false;
        // Mash B 6 times (alternating press/release every 2 ticks).
        for i in 0..12 {
            let input = if i % 2 == 0 { &press_b } else { &release };
            b.tick(input, TickEvents::default());
            if let Some(act) = running_content_action(&b, p0)
                && content.defs.action(act).key == "guts/machine-gun"
            {
                saw_machine_gun = true;
            }
        }
        for _ in 0..60 {
            b.tick(&release, TickEvents::default());
            if let Some(act) = running_content_action(&b, p0)
                && content.defs.action(act).key == "guts/machine-gun"
            {
                saw_machine_gun = true;
            }
            if let Some(cid) = b.objects.get(p1).collision
                && b.collision.get(cid).status_timers[saito_battle::collision::timer::FLASH] > 0
            {
                saw_flash = true;
            }
        }
        assert!(saw_machine_gun, "Guts Style B-mashing should launch guts/machine-gun");
        assert!(saw_flash, "Guts Machine Gun finisher should inflict mercy invulnerability flash");
        let dmg_dealt = hp_before - b.objects.get(p1).hp;
        // At Attack Lv 1 with Guts 2x buster_mult, each shot deals 2 damage; 6 MG shots (+ initial buster) deal >= 12.
        assert!(dmg_dealt >= 12, "Guts Machine Gun should deal at least 12 total damage (6x2), dealt {dmg_dealt}");

        // 4. Shield Style (A6BE 0x0804735E / 0x080B04A2):
        // - Starts with a 10 HP Barrier (not 100 HP FirstBar!) that breaks cleanly on 10 damage and frees its visual.
        // - Has NO innate B+Left Shield (that was EXE2); installing the Shield NCP enables B+Left (`0c-03` anim 2 -> 3).
        let mut shield_side = make_side("shield", Some("wood"));
        let mut b_plain = start_fight(&shield_side, &normal);
        let p0_plain = b_plain.player(0).unwrap();
        let ai_plain = b_plain.objects.get(p0_plain).actor.unwrap();
        assert!(
            b_plain.actors.get(ai_plain).back_special.is_none(),
            "Shield Style alone should not grant innate B+Left Shield in EXE3"
        );
        let c0_plain = b_plain.objects.get(p0_plain).collision.unwrap();
        assert_eq!(b_plain.collision.get(c0_plain).barrier, 1, "Shield Style starts with ID 1 Barrier");
        assert_eq!(b_plain.collision.get(c0_plain).barrier_hp, 10, "Shield Style starts with 10 HP Barrier");
        assert!(b_plain.actors.get(ai_plain).barrier_visual.is_some(), "barrier visual should be up");

        // Side 1 fires a 10-damage Charged Shot at Side 0: should break the 10 HP barrier and free its visual.
        // Normal MegaMan Lv 1 ROM charge is 211 ticks.
        let p1_hold_b = [PlayerTick::default(), PlayerTick { held: keys::B, ..Default::default() }];
        for _ in 0..220 {
            b_plain.tick(&p1_hold_b, TickEvents::default());
        }
        for _ in 0..40 {
            b_plain.tick(&release, TickEvents::default());
        }
        assert_eq!(b_plain.collision.get(c0_plain).barrier, 0, "10-dmg hit should break Shield Style's 10 HP barrier");
        assert_eq!(b_plain.collision.get(c0_plain).barrier_hp, 0);
        assert_eq!(b_plain.objects.get(p0_plain).hp, 1000, "barrier absorbs the breaking hit");
        assert!(
            b_plain.actors.get(ai_plain).barrier_visual.is_none(),
            "barrier visual should unlink and free immediately on break"
        );
        // Subsequent buster shot should now damage Side 0 directly.
        let p1_tap_b = [PlayerTick::default(), PlayerTick { held: keys::B, ..Default::default() }];
        b_plain.tick(&p1_tap_b, TickEvents::default());
        for _ in 0..25 {
            b_plain.tick(&release, TickEvents::default());
        }
        assert!(b_plain.objects.get(p0_plain).hp < 1000, "after barrier breaks, subsequent hits damage HP");

        let shield_prog = ids::entry(&content, "exe3", "navicust_programs", "shield").unwrap();
        let blue = program_colors(&content, shield_prog).iter().position(|c| *c == "blue").unwrap() as u8;
        set_navicust(
            &content,
            &mut shield_side,
            &[PlacedProgram { program: shield_prog, color: blue, x: 3, y: 3, rotation: 0, compressed: false }],
            0,
        );
        assert_eq!(Checked::of(&content, "exe3", &shield_side).problems, Vec::new());
        let mut b = start_fight(&shield_side, &normal);
        let p0 = b.player(0).unwrap();
        let b_left = [PlayerTick { held: keys::B | keys::LEFT, ..Default::default() }, PlayerTick::default()];
        let mut saw_shield_up = false;
        let mut saw_shield_fade = false;
        for i in 0..60 {
            let input = if i < 2 { &b_left } else { &release };
            b.tick(input, TickEvents::default());
            for slot in 0..b.objects.capacity(saito_battle::object::Pool::Attack) {
                let r = saito_battle::object::ObjectRef { pool: saito_battle::object::Pool::Attack, slot };
                if !b.objects.is_allocated(r) {
                    continue;
                }
                if b.local_kind_key(r) == "guard-shield" {
                    let s = b.objects.sprite(r);
                    if s.anim == 2 {
                        saw_shield_up = true;
                        assert_eq!(
                            b.objects.get(r).pos,
                            b.objects.get(p0).pos,
                            "guard-shield should sit at owner.pos without extra X offset"
                        );
                    } else if s.anim == 3 {
                        saw_shield_fade = true;
                    }
                }
            }
        }
        assert!(saw_shield_up, "Shield NCP B+Left should raise guard-shield with 0c-03 anim 2");
        assert!(saw_shield_fade, "Shield NCP guard-shield should fade with 0c-03 anim 3");

        // 5. Shadow Style (A6BE 0x080473B0 / 0x080B5544 / 0x080B5570 / 0x080B1FB6):
        // - Overrides elemental charge shots (Heat/Aqua/Elec/Wood) with Shadow Invis while keeping body element.
        // - Fixed 101-tick charge time (0x02D8) unaffected by Charge+ / BustrMAX.
        // - Grants 80t INVISIBLE (blinks 1t off/on without white flash, evades non-piercing attacks), then expires.
        // - Installing WeapLV+1 restores the elemental charge shot starting at Lv 1 damage (50 for Heat).
        for (elem, expected_elem) in [("heat", 1u8), ("aqua", 2), ("elec", 3), ("wood", 4)] {
            let shadow = make_side("shadow", Some(elem));
            let b = start_fight(&shadow, &normal);
            let p0 = b.player(0).unwrap();
            assert_eq!(b.objects.get(p0).element, expected_elem, "shadow/{elem} keeps body element");
            let ai_id = b.objects.get(p0).actor.unwrap();
            let cs_handle = b.actors.get(ai_id).charge_shot.expect("shadow charge_shot");
            assert_eq!(
                content.defs.weapon(cs_handle).key,
                "megaman/charged-shot/shadow",
                "shadow/{elem} must override elemental charge shot with shadow invis"
            );
        }

        // Fixed charge time (ignores BustrMAX Charge 5) + 80t Invis behavior + evasion.
        let mut shadow_heat = make_side("shadow", Some("heat"));
        let bustrmax_prog = ids::entry(&content, "exe3", "navicust_programs", "bustrmax").unwrap();
        let pink = program_colors(&content, bustrmax_prog).iter().position(|c| *c == "pink").unwrap() as u8;
        set_navicust(
            &content,
            &mut shadow_heat,
            &[PlacedProgram { program: bustrmax_prog, color: pink, x: 2, y: 2, rotation: 0, compressed: false }],
            0,
        );
        let mut b = start_fight(&shadow_heat, &normal);
        let p0 = b.player(0).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        let ai0 = b.objects.get(p0).actor.unwrap();
        assert_eq!(b.stats[0].charge, 4, "BustrMAX sets Charge Lv 5 (index 4)");
        let hold_b = [PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()];
        // At tick 100 (just before 101), Shadow Invis must NOT be full charge yet even with Charge Lv 5.
        for _ in 0..100 {
            b.tick(&hold_b, TickEvents::default());
        }
        assert_eq!(b.actors.get(ai0).charge_level, 1, "Shadow Invis ignores Charge+1 (not full at tick 100)");
        b.tick(&hold_b, TickEvents::default());
        assert_eq!(b.actors.get(ai0).charge_level, 2, "Shadow Invis reaches full charge at tick 101");

        // Release B -> triggers shadow-action -> 80t INVISIBLE.
        b.tick(&release, TickEvents::default());
        let mut saw_shadow_action = false;
        let mut saw_invis_fx = false;
        let mut invis_ticks = 0u32;
        let mut saw_white_during_invis = false;
        let mut saw_hidden_during_invis = false;
        let hp0_before = b.objects.get(p0).hp;
        for t in 0..98 {
            // Opponent fires buster shots while P0 is invisible (at t=15) and after invis ends (at t=88).
            let p1_in = if t == 15 || t == 88 {
                PlayerTick { held: keys::B, ..Default::default() }
            } else {
                PlayerTick::default()
            };
            b.tick(&[PlayerTick::default(), p1_in], TickEvents::default());
            if let Some(act) = running_content_action(&b, p0)
                && content.defs.action(act).key == "megaman/charged-shot/shadow-action"
            {
                saw_shadow_action = true;
            }
            for slot in 0..b.objects.capacity(saito_battle::object::Pool::Effect) {
                let r = saito_battle::object::ObjectRef { pool: saito_battle::object::Pool::Effect, slot };
                if b.objects.is_allocated(r)
                    && let Some(sh) = b.objects.sprite(r).id
                    && content.assets.name(saito_content_api::AssetKind::Sprite, sh.0) == Some("heal")
                {
                    saw_invis_fx = true;
                }
            }
            let c = b.collision.get(c0);
            if c.f1 & saito_battle::collision::f1::INVISIBLE != 0 {
                invis_ticks += 1;
                if b.objects.sprite(p0).look.white {
                    saw_white_during_invis = true;
                }
                if b.objects.get(p0).flags & saito_battle::object::flags::VISIBLE == 0 {
                    saw_hidden_during_invis = true;
                }
            }
            if t == 30 {
                assert_eq!(b.objects.get(p0).hp, hp0_before, "Shadow Invis must evade non-piercing buster hit");
            }
        }
        assert!(saw_shadow_action, "releasing charged B in Shadow Style must run shadow-action");
        assert!(saw_invis_fx, "Shadow Invis must spawn 0c-06 (`heal`) effect 0x13, not smoke puff");
        assert!(
            (79..=81).contains(&invis_ticks),
            "Shadow Invis must last ~80 ticks (ROM 0x50), observed {invis_ticks}"
        );
        assert!(!saw_white_during_invis, "Shadow Invis must blink without mercy white flash");
        assert!(saw_hidden_during_invis, "Shadow Invis must blink invisible frames");
        assert_eq!(
            b.collision.get(c0).f1 & saito_battle::collision::f1::INVISIBLE,
            0,
            "Shadow Invis must expire after 80 ticks"
        );
        assert!(b.objects.get(p0).hp < hp0_before, "after Shadow Invis expires, buster shots deal damage again");

        // Installing WeapLV+1 on HeatShadow restores Heat Flamethrower at Level 1 (50 dmg).
        let mut shadow_heat_wlv = make_side("shadow", Some("heat"));
        let weaplv_prog = ids::entry(&content, "exe3", "navicust_programs", "weaplv-1").unwrap();
        let white = program_colors(&content, weaplv_prog).iter().position(|c| *c == "white").unwrap() as u8;
        set_navicust(
            &content,
            &mut shadow_heat_wlv,
            &[PlacedProgram { program: weaplv_prog, color: white, x: 2, y: 2, rotation: 0, compressed: false }],
            0,
        );
        assert_eq!(Checked::of(&content, "exe3", &shadow_heat_wlv).problems, Vec::new());
        let mut b_wlv = start_fight(&shadow_heat_wlv, &normal);
        let p0_wlv = b_wlv.player(0).unwrap();
        let ai_wlv = b_wlv.objects.get(p0_wlv).actor.unwrap();
        let cs_wlv = b_wlv.actors.get(ai_wlv).charge_shot.expect("charge_shot with WeapLV+1");
        assert_eq!(
            content.defs.weapon(cs_wlv).key,
            "megaman/charged-shot/heat",
            "WeapLV+1 on HeatShadow must restore Heat elemental charge shot"
        );
        // Heat Lv 1 ROM charge is 271 ticks.
        for _ in 0..280 {
            b_wlv.tick(&hold_b, TickEvents::default());
        }
        b_wlv.tick(&release, TickEvents::default());
        let mut saw_heat_dmg = None;
        for _ in 0..30 {
            b_wlv.tick(&release, TickEvents::default());
            for slot in 0..b_wlv.objects.capacity(saito_battle::object::Pool::Attack) {
                let r = saito_battle::object::ObjectRef { pool: saito_battle::object::Pool::Attack, slot };
                if b_wlv.objects.is_allocated(r) && b_wlv.local_kind_key(r) == "megaman/charged-shot/flamethrower" {
                    saw_heat_dmg = Some(b_wlv.objects.get(r).damage);
                    break;
                }
            }
            if saw_heat_dmg.is_some() {
                break;
            }
        }
        assert_eq!(saw_heat_dmg, Some(50), "HeatShadow + 1x WeapLV+1 must fire Lv 1 Heat Flamethrower (50 dmg)");
    }

    #[test]
    fn exe3_bug_style_matches_original_mechanics() {
        use saito_battle::collision::{f1, timer};
        use saito_battle::input::{ScreenChoice, keys};
        use saito_battle::{Battle, PlayerTick, TickEvents};

        let content = crate::testing::exe3_content();
        let builds = Builds::of(&content, "exe3").unwrap();
        let make_side = |style: &str, elem: Option<&str>| {
            let mut side = builds.new_build(&content, "white").unwrap();
            builds.take_preset(&content, &mut side, "style_type", style).unwrap();
            if let Some(el) = elem {
                builds.take_preset(&content, &mut side, "style_element", el).unwrap();
            }
            side
        };

        let normal = make_side("normal", None);
        let bug_side = make_side("bug", Some("elec"));

        // Static build preview (`round_stats` / `round_setup`) must stay clean and deterministic
        // before battle start.
        let preview_match = Match {
            sides: [bug_side.clone(), normal.clone()],
            ..Match::empty(&content, "exe3").unwrap()
        };
        let preview_stats = crate::check::round_stats(&content, &preview_match).unwrap();
        assert_eq!(
            (
                preview_stats[0].attack,
                preview_stats[0].rapid,
                preview_stats[0].charge,
                preview_stats[0].first_barrier,
                preview_stats[0].bugs.buster_blanks,
                preview_stats[0].bugs.hp_drain,
                preview_stats[0].bugs.custom_drain,
            ),
            (0, 0, 0, None, 0, 0, 0),
            "Bug Style must roll at battle start (round_start), not during static round_setup"
        );

        let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
        let idle = PlayerTick::default();
        let run_to_fight = |p0: &Side, p1: &Side, seed: u32| -> (Battle, u8) {
            let m = Match {
                sides: [p0.clone(), p1.clone()],
                ..Match::empty(&content, "exe3").unwrap()
            };
            let mut b = Battle::new(m.round(&content, seed), content.clone());
            let mut first_hand_size = 0u8;
            for _ in 0..400 {
                if let Some(screen) = b.custom.sides[0].screen.as_ref() {
                    first_hand_size = screen.hand_size;
                }
                b.tick(&[ok.clone(), ok.clone()], TickEvents::default());
                if !b.paused && b.round.battle_time >= 2 {
                    break;
                }
            }
            assert!(!b.paused, "fight must start for seed {seed}");
            (b, first_hand_size)
        };

        let read_move_bug = |b: &Battle| -> u8 {
            match b.stats[0].game_stat(&content, "move_bug") {
                Some(saito_content_api::FieldValue::U8(v)) => v,
                other => panic!("unexpected move_bug stat: {other:?}"),
            }
        };

        let mut saw_barrier = false;
        let mut saw_invuln = false;
        let mut saw_buster_max = false;
        let mut saw_custom10 = false;
        let mut saw_move_up = false;
        let mut saw_move_down = false;
        let mut saw_blanks = false;
        let mut saw_custom_drain = false;
        let mut saw_hp_drain = false;
        let mut custom10_seed = None;
        let mut invuln_seed = None;

        for i in 1..=100u32 {
            let seed = 0xA338_244Fu32.wrapping_add(i.wrapping_mul(0x9E37_79B9));
            let (b, hand_size) = run_to_fight(&bug_side, &normal, seed);
            assert_eq!(
                b.gauge.rate, 0x20,
                "Bug Style must never modify custom gauge rate (seed {seed}, rate {:#x})",
                b.gauge.rate
            );

            let p0 = b.player(0).unwrap();
            let c0 = b.objects.get(p0).collision.unwrap();
            let col = b.collision.get(c0);

            let has_barrier = b.stats[0].first_barrier.is_some();
            let has_invuln = col.f1 & f1::INVULNERABLE != 0 && col.status_timers[timer::INVULNERABLE] >= 590;
            let has_buster_max = (b.stats[0].attack, b.stats[0].rapid, b.stats[0].charge) == (4, 4, 4);
            let has_custom10 = hand_size == 10;

            assert_eq!(
                col.f1 & f1::INVISIBLE,
                0,
                "Bug Style opening invincibility must use invulnerable (green glow), not invisible (seed {seed})"
            );

            let pos_count = [has_barrier, has_invuln, has_buster_max, has_custom10]
                .into_iter()
                .filter(|&x| x)
                .count();
            assert_eq!(
                pos_count, 2,
                "Bug Style must grant exactly 2 distinct positive bugs (seed {seed}: barrier={has_barrier}, invuln={has_invuln}, buster={has_buster_max}, custom10={has_custom10})"
            );

            let mb = read_move_bug(&b);
            let has_move = mb == 0x40 || mb == 0x80;
            let has_blanks = b.stats[0].bugs.buster_blanks == 6;
            let has_cdrain = b.stats[0].bugs.custom_drain == 32;
            let has_hdrain = b.stats[0].bugs.hp_drain == 32;
            assert!(
                mb == 0 || mb == 0x40 || mb == 0x80,
                "Bug Style forced movement must be UP (0x40) or DOWN (0x80), got {mb:#x} (seed {seed})"
            );
            let neg_count = [has_move, has_blanks, has_cdrain, has_hdrain]
                .into_iter()
                .filter(|&x| x)
                .count();
            assert_eq!(
                neg_count, 1,
                "Bug Style must inflict exactly 1 negative bug (seed {seed}: move={mb:#x}, blanks={}, cdrain={}, hdrain={})",
                b.stats[0].bugs.buster_blanks, b.stats[0].bugs.custom_drain, b.stats[0].bugs.hp_drain
            );

            saw_barrier |= has_barrier;
            saw_invuln |= has_invuln;
            saw_buster_max |= has_buster_max;
            saw_custom10 |= has_custom10;
            saw_move_up |= mb == 0x40;
            saw_move_down |= mb == 0x80;
            saw_blanks |= has_blanks;
            saw_custom_drain |= has_cdrain;
            saw_hp_drain |= has_hdrain;
            if has_custom10 && custom10_seed.is_none() {
                custom10_seed = Some(seed);
            }
            if has_invuln && invuln_seed.is_none() {
                invuln_seed = Some(seed);
            }
        }

        assert!(saw_barrier, "Barrier 100 positive bug should appear across 100 seeds");
        assert!(saw_invuln, "10-second Invincible positive bug should appear across 100 seeds");
        assert!(saw_buster_max, "Buster MAX positive bug should appear across 100 seeds");
        assert!(saw_custom10, "Custom 10 positive bug should appear across 100 seeds");
        assert!(saw_move_up && saw_move_down, "Forced Up and Down movement bugs should both appear");
        assert!(saw_blanks, "Buster Blank (3/8) negative bug should appear across 100 seeds");
        assert!(saw_custom_drain, "Custom HP Drain negative bug should appear across 100 seeds");
        assert!(saw_hp_drain, "Battle HP Drain negative bug should appear across 100 seeds");

        // Verify Custom 10 + stats persist unchanged into Turn 2 (no per-turn re-roll) and
        // Custom Gauge stays at normal rate (0x20) across turn transitions.
        let seed_turn2 = custom10_seed.expect("found a Custom 10 seed");
        let (mut b2, _) = run_to_fight(&bug_side, &normal, seed_turn2);
        let turn1_snapshot = (
            b2.stats[0].attack,
            b2.stats[0].rapid,
            b2.stats[0].charge,
            b2.stats[0].bugs.buster_blanks,
            b2.stats[0].bugs.hp_drain,
            b2.stats[0].bugs.custom_drain,
            read_move_bug(&b2),
        );
        // Wait for the custom gauge to fill naturally (512 ticks at 0x20).
        for _ in 0..560 {
            b2.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b2.gauge.value >= saito_battle::hud::CustomGauge::FULL {
                break;
            }
        }
        assert_eq!(b2.gauge.rate, 0x20, "gauge rate must remain normal 0x20 during turn 1");
        let open_custom = [PlayerTick { held: keys::L, ..Default::default() }, idle.clone()];
        let mut turn2_hand_size = None;
        for _ in 0..400 {
            if let Some(screen) = b2.custom.sides[0].screen.as_ref() {
                turn2_hand_size = Some(screen.hand_size);
                b2.tick(&[ok.clone(), ok.clone()], TickEvents::default());
            } else if turn2_hand_size.is_none() {
                b2.tick(&open_custom, TickEvents::default());
            } else {
                b2.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                if !b2.paused {
                    break;
                }
            }
        }
        assert_eq!(turn2_hand_size, Some(10), "Custom 10 perk must persist into turn 2");
        assert_eq!(b2.gauge.rate, 0x20, "gauge rate must stay 0x20 after returning from Custom Screen");
        let turn2_snapshot = (
            b2.stats[0].attack,
            b2.stats[0].rapid,
            b2.stats[0].charge,
            b2.stats[0].bugs.buster_blanks,
            b2.stats[0].bugs.hp_drain,
            b2.stats[0].bugs.custom_drain,
            read_move_bug(&b2),
        );
        assert_eq!(turn2_snapshot, turn1_snapshot, "Bug Style must not re-roll stats on turn 2");

        // Verify 10-second invincibility lasts ~600 ticks of combat and expires cleanly.
        let seed_inv = invuln_seed.expect("found an Invincible seed");
        let (mut b_inv, _) = run_to_fight(&bug_side, &normal, seed_inv);
        let p0_inv = b_inv.player(0).unwrap();
        let c0_inv = b_inv.objects.get(p0_inv).collision.unwrap();
        assert!(b_inv.collision.get(c0_inv).f1 & f1::INVULNERABLE != 0);
        for _ in 0..550 {
            b_inv.tick(&[idle.clone(), idle.clone()], TickEvents::default());
        }
        assert!(
            b_inv.collision.get(c0_inv).f1 & f1::INVULNERABLE != 0,
            "10s invincibility must still be active around 550 ticks"
        );
        for _ in 0..60 {
            b_inv.tick(&[idle.clone(), idle.clone()], TickEvents::default());
        }
        assert_eq!(
            b_inv.collision.get(c0_inv).f1 & f1::INVULNERABLE,
            0,
            "10s invincibility must expire after 600 ticks"
        );

        // Verify BugStop does NOT suppress Bug Style's own negative bugs.
        let mut bug_with_stop = bug_side.clone();
        let bugstop_prog = ids::entry(&content, "exe3", "navicust_programs", "bugstop").unwrap();
        let white = program_colors(&content, bugstop_prog).iter().position(|c| *c == "white").unwrap() as u8;
        set_navicust(
            &content,
            &mut bug_with_stop,
            &[PlacedProgram { program: bugstop_prog, color: white, x: 3, y: 3, rotation: 0, compressed: false }],
            0,
        );
        assert_eq!(Checked::of(&content, "exe3", &bug_with_stop).problems, Vec::new());
        for seed in 1..=20u32 {
            let (b_stop, _) = run_to_fight(&bug_with_stop, &normal, seed);
            let mb = read_move_bug(&b_stop);
            let neg_count = [
                mb == 0x40 || mb == 0x80,
                b_stop.stats[0].bugs.buster_blanks == 6,
                b_stop.stats[0].bugs.custom_drain == 32,
                b_stop.stats[0].bugs.hp_drain == 32,
            ]
            .into_iter()
            .filter(|&x| x)
            .count();
            assert_eq!(
                neg_count, 1,
                "BugStop must not suppress Bug Style's negative bug (seed {seed})"
            );
        }

        // Verify Bug Style clears pre-existing NaviCust buster/move/hp/custom-drain bugs
        // before applying its single rolled negative bug (A6BE 0x08007578..0x08007586), and
        // verify EXE3 NaviCust Lv1 HP drain uses the authentic 32-tick period (mask 0x1F).
        let mut bug_with_nc_hp_bug = bug_side.clone();
        let hp100_prog = ids::entry(&content, "exe3", "navicust_programs", "hp-100").unwrap();
        let hp_white = program_colors(&content, hp100_prog).iter().position(|c| *c == "white").unwrap() as u8;
        set_navicust(
            &content,
            &mut bug_with_nc_hp_bug,
            &[PlacedProgram { program: hp100_prog, color: hp_white, x: 3, y: 3, rotation: 0, compressed: false }],
            0,
        );
        let nc_preview = crate::check::round_stats(
            &content,
            &Match {
                sides: [bug_with_nc_hp_bug.clone(), normal.clone()],
                ..Match::empty(&content, "exe3").unwrap()
            },
        )
        .unwrap();
        assert_eq!(nc_preview[0].bugs.hp_drain, 32, "EXE3 NaviCust Lv1 HP drain must be 32 ticks (ROM mask 0x1F)");
        let mut saw_cleared_hp_drain = false;
        for i in 1..=20u32 {
            let seed = 0xA338_244Fu32.wrapping_add(i.wrapping_mul(0x9E37_79B9));
            let (b_nc, _) = run_to_fight(&bug_with_nc_hp_bug, &normal, seed);
            let mb = read_move_bug(&b_nc);
            let neg_count = [
                mb == 0x40 || mb == 0x80,
                b_nc.stats[0].bugs.buster_blanks == 6,
                b_nc.stats[0].bugs.custom_drain == 32,
                b_nc.stats[0].bugs.hp_drain == 32,
            ]
            .into_iter()
            .filter(|&x| x)
            .count();
            assert_eq!(
                neg_count, 1,
                "Bug Style must clear NaviCust hp_drain and leave only its 1 rolled negative bug (seed {seed})"
            );
            saw_cleared_hp_drain |= b_nc.stats[0].bugs.hp_drain == 0;
        }
        assert!(saw_cleared_hp_drain, "NaviCust hp_drain should be cleared when Bug Style rolls a different negative bug");
    }

    /// EXE3 NaviCust Style color rules, ModTools automatic Error-Code bypass (limit 1),
    /// EX Codes with un-BugStop-able side effects, Option-B coexistence conflict, and
    /// single Unrestricted ruleset preset with `navicust_ex_code` category.
    #[test]
    fn exe3_navicust_style_colors_modtools_and_ex_codes() {
        use crate::testing::{PlacedProgram, program_colors, set_navicust};
        use crate::Wrong;
        use saito_battle::rules::Fact;
        use saito_content_api::{Registry, Value};

        let content = crate::testing::exe3_content();
        let builds = Builds::of(&content, "exe3").unwrap();
        let rulesets = crate::ruleset::Rulesets::of(&content, "exe3").expect("exe3 rulesets");
        assert_eq!(rulesets.presets.len(), 4);
        assert_eq!(rulesets.presets[0].name, crate::ruleset::Name::Preset("unrestricted".into()));
        assert!(rulesets.presets[0].one_per_build, "legal unrestricted is single-version");
        assert!(rulesets.category("navicust_ex_code").is_some());

        let base = builds.new_build(&content, "white").unwrap();
        let hubbatc = ids::entry(&content, "exe3", "navicust_programs", "hubbatc").unwrap();
        let sprarmor = ids::entry(&content, "exe3", "navicust_programs", "sprarmor").unwrap();
        let bugstop = ids::entry(&content, "exe3", "navicust_programs", "bugstop").unwrap();
        let ex_hp350 = ids::entry(&content, "exe3", "navicust_ex_codes", "hp-350").unwrap();
        let ex_airshoes = ids::entry(&content, "exe3", "navicust_ex_codes", "airshoes").unwrap();
        let ex_gigfldr1 = ids::entry(&content, "exe3", "navicust_ex_codes", "gigfldr1").unwrap();

        let orange = program_colors(&content, hubbatc).iter().position(|c| *c == "orange").unwrap() as u8;
        let red = program_colors(&content, sprarmor).iter().position(|c| *c == "red").unwrap() as u8;
        let white = program_colors(&content, bugstop).iter().position(|c| *c == "white").unwrap() as u8;

        // 1. Single off-color program (HubBatc orange on Custom Style) passes via automatic ModTools Error-Code bypass.
        let mut bypass_ok = base.clone();
        builds.take_preset(&content, &mut bypass_ok, "style_type", "custom").unwrap();
        set_navicust(&content, &mut bypass_ok, &[PlacedProgram { program: hubbatc, color: orange, x: 3, y: 3, rotation: 0, compressed: true }], 0);
        let checked = Checked::of(&content, "exe3", &bypass_ok);
        assert!(checked.problems.is_empty(), "1 off-color piece must pass via auto bypass: {:?}", checked.problems);

        // 2. Two off-color programs (HubBatc orange + SprArmor red on Custom Style) exceed ModTools limit 1.
        let mut two_off = bypass_ok.clone();
        set_navicust(
            &content,
            &mut two_off,
            &[
                PlacedProgram { program: hubbatc, color: orange, x: 2, y: 3, rotation: 0, compressed: true },
                PlacedProgram { program: sprarmor, color: red, x: 4, y: 3, rotation: 0, compressed: true },
            ],
            0,
        );
        let checked_two = Checked::of(&content, "exe3", &two_off);
        let over: Vec<_> = checked_two.problems.iter().filter(|p| matches!(p.what, Wrong::ColorBypassLimit(_))).collect();
        assert_eq!(over.len(), 2, "both off-color pieces should be flagged: {:?}", checked_two.problems);

        // Switching to Guts Style makes red SprArmor native, leaving only orange HubBatc -> valid!
        let mut guts_ok = two_off.clone();
        builds.take_preset(&content, &mut guts_ok, "style_type", "guts").unwrap();
        assert!(Checked::of(&content, "exe3", &guts_ok).problems.is_empty());

        // 3. Option-B coexistence conflict: 1 off-color program + 1 EX Code flags both.
        let mut conflict = bypass_ok.clone();
        conflict.set_fact(&content, "navicust_ex_code", &[Fact::Value(Value::Def(Registry::Entry, ex_hp350.0))]).unwrap();
        let checked_conflict = Checked::of(&content, "exe3", &conflict);
        assert!(checked_conflict.problems.iter().any(|p| p.what == Wrong::ModToolsConflict && p.field.as_deref() == Some("navicust_programs") && p.entry == Some(0)));
        assert!(checked_conflict.problems.iter().any(|p| p.what == Wrong::ModToolsConflict && p.field.as_deref() == Some("navicust_ex_code")));

        // 4. Clean EX Code (HP+350) works with 0 off-color pieces and adds +350 HP.
        let mut clean_ex = base.clone();
        clean_ex.set_fact(&content, "navicust_ex_code", &[Fact::Value(Value::Def(Registry::Entry, ex_hp350.0))]).unwrap();
        let mut checked_clean = Checked::of(&content, "exe3", &clean_ex);
        assert!(checked_clean.problems.is_empty(), "{:?}", checked_clean.problems);
        let ov_clean = checked_clean.overview(&content, &clean_ex).unwrap();
        assert_eq!(ov_clean.hp.added(), 350);
        assert!(ov_clean.bugs.is_empty());

        // 5. EX Code side-effects (Custom -1 / Poison trail) survive BugStop!
        let mut ex_with_bugstop = base.clone();
        set_navicust(&content, &mut ex_with_bugstop, &[PlacedProgram { program: bugstop, color: white, x: 3, y: 3, rotation: 0, compressed: true }], 0);
        ex_with_bugstop.set_fact(&content, "navicust_ex_code", &[Fact::Value(Value::Def(Registry::Entry, ex_airshoes.0))]).unwrap();
        let mut checked_air = Checked::of(&content, "exe3", &ex_with_bugstop);
        assert!(checked_air.problems.is_empty(), "{:?}", checked_air.problems);
        let ov_air = checked_air.overview(&content, &ex_with_bugstop).unwrap();
        assert_eq!(ov_air.custom.added(), -1, "AirShoes EX must reduce Custom by 1 even with BugStop");
        assert!(ov_air.bugs.iter().any(|b| matches!(b, Bug::Named { key, .. } if key == "ex_custom_1")));

        // 6. GigaChip+1 EX Code raises Giga limit +1 and sets poison panel trail (4) even with BugStop.
        let mut ex_giga = base.clone();
        set_navicust(&content, &mut ex_giga, &[PlacedProgram { program: bugstop, color: white, x: 3, y: 3, rotation: 0, compressed: true }], 0);
        ex_giga.set_fact(&content, "navicust_ex_code", &[Fact::Value(Value::Def(Registry::Entry, ex_gigfldr1.0))]).unwrap();
        let stats_giga = crate::check::round_stats(&content, &Match { sides: [ex_giga.clone(), base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        assert_eq!(stats_giga[0].giga_level, 2);
        assert_eq!(stats_giga[0].bugs.panel_trail_kind, 4, "GigaChip+1 EX must set poison panel trail even with BugStop");
    }

    /// Regression checks for S-190 (HubBatc effects), S-191 (Barrier vs Aura depth layer),
    /// S-193 (Bug Style frame-0 part_palette), and S-194 (version-grouped Giga library order).
    #[test]
    fn exe3_hubbatc_barrier_layer_bug_style_palette_and_giga_order() {
        use crate::testing::{PlacedProgram, program_colors, set_navicust};
        use saito_battle::object::Pool;

        let content = crate::testing::exe3_content();
        let builds = Builds::of(&content, "exe3").unwrap();
        let base = builds.new_build(&content, "white").unwrap();

        // S-190: HubBatc grants BrakBust + BrakChrg + SprArmor + FlotShoe + AirShoes + UnderSht + Shield + Custom+1 + MegFldr+1,
        // and does NOT grant FirstBarrier (0x0803CC90).
        let hubbatc = ids::entry(&content, "exe3", "navicust_programs", "hubbatc").unwrap();
        let orange = program_colors(&content, hubbatc).iter().position(|c| *c == "orange").unwrap() as u8;
        let mut hub_side = base.clone();
        builds.take_preset(&content, &mut hub_side, "style_type", "guts").unwrap();
        set_navicust(&content, &mut hub_side, &[PlacedProgram { program: hubbatc, color: orange, x: 3, y: 3, rotation: 0, compressed: true }], 0);
        let stats = crate::check::round_stats(&content, &Match { sides: [hub_side.clone(), base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        assert!(stats[0].first_barrier.is_none(), "EXE3 HubBatc must not grant FirstBarrier (S-190)");
        assert!(stats[0].super_armor && stats[0].float_shoes && stats[0].air_shoes && stats[0].undershirt);
        assert_eq!(stats[0].custom_level, 6);
        assert_eq!(stats[0].mega_level, 6);
        assert!(stats[0].weapons.back_special.is_some());
        assert_eq!(stats[0].game_stat(&content, "brake_buster"), Some(saito_content_api::FieldValue::Bool(true)), "EXE3 HubBatc grants BrakBust (0x0803CC90)");
        assert_eq!(stats[0].game_stat(&content, "brake_charge"), Some(saito_content_api::FieldValue::Bool(true)), "EXE3 HubBatc grants BrakChrg (0x0803CC90)");

        // S-193: EXE3 sets `load_sets_part_palette = true` so Bug Style applies OAM part palette (+15) on frame 0,
        // before Turn 1 starts (during intro / Custom Screen and in Deck Builder overview).
        assert!(content.rules().effects.load_sets_part_palette, "EXE3 must set load_sets_part_palette = true (S-193)");
        let mut bug_side = base.clone();
        builds.take_preset(&content, &mut bug_side, "style_type", "bug").unwrap();
        builds.take_preset(&content, &mut bug_side, "style_element", "heat").unwrap();
        let mut b_bug = crate::check::set_up(&content, &Match { sides: [bug_side, base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        b_bug.tick(&Default::default(), Default::default());
        let p0 = b_bug.player(0).expect("player 0 spawned");
        let spr = b_bug.objects.sprite(p0);
        assert_eq!(spr.anim, 7, "Bug Style idle anim is 7");
        assert_eq!(spr.look.palette, 6, "HeatBug base palette is 6 (+15 from anim 7 OAM = 21)");
        assert!(spr.look.part_palette.is_some(), "Bug Style must resolve part_palette immediately on load before Turn 1 (S-193)");

        // S-191: Plain Barriers render at `y = owner.y, z = owner.z` (in front of MegaMan);
        // Auras render at `y = owner.y - 1px, z = owner.z - 5px` (behind MegaMan).
        let mut shield_side = base.clone();
        builds.take_preset(&content, &mut shield_side, "style_type", "shield").unwrap();
        let mut b_bar = crate::check::set_up(&content, &Match { sides: [shield_side, base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        for _ in 0..3 {
            b_bar.tick(&Default::default(), Default::default());
        }
        let mp = b_bar.player(0).expect("player 0");
        let mpos = b_bar.objects.get(mp).pos;
        let vis = b_bar
            .objects
            .in_order()
            .find(|&r| r.pool == Pool::Effect && b_bar.local_kind_key(r) == "barrier-visual")
            .expect("Shield Style spawns starting Barrier visual");
        let vpos = b_bar.objects.get(vis).pos;
        assert_eq!(vpos.y, mpos.y, "EXE3 plain Barrier must share owner.y to draw in front of MegaMan (S-191)");
        assert_eq!(vpos.z, mpos.z, "EXE3 plain Barrier must have z_ofs = 0 (S-191)");

        // S-194: EXE3 version-exclusive Giga chips are grouped cleanly by version in library.toml.
        let lib = saito_content::library::load(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/exe3")))
            .expect("load exe3 library.toml")
            .expect("exe3 library.toml exists");
        let white_gigas = ["navrcycl", "bass", "serenade", "balance", "alpharmsg"];
        let blue_gigas = ["foldrbak", "bass-137", "darkaura", "deltaray", "alpharmom"];
        let rank = |k: &str| lib.chip_rank(k).expect(k);
        let white_ranks: Vec<_> = white_gigas.iter().map(|k| rank(k)).collect();
        let blue_ranks: Vec<_> = blue_gigas.iter().map(|k| rank(k)).collect();
        assert!(white_ranks.windows(2).all(|w| w[0].0 == w[1].0 && w[0].1 + 1 == w[1].1), "White Gigas must be contiguous: {white_ranks:?}");
        assert!(blue_ranks.windows(2).all(|w| w[0].0 == w[1].0 && w[0].1 + 1 == w[1].1), "Blue Gigas must be contiguous: {blue_ranks:?}");
        assert!(white_ranks.last().unwrap().1 < blue_ranks.first().unwrap().1, "White Gigas precede Blue Gigas");
        assert!(blue_ranks.last().unwrap().1 < rank("bassgs").1, "BassGS follows version-exclusive Gigas");
    }

    /// S-199: EXE3 BustrMAX (`0x2F`) carries an inherent auto-chip bug (`bug_type = 0x0B -> NaviStat 0x1E = 1`,
    /// A6BE `0x0803B740` / `0x080B0C54`):
    /// - Shows in NC overview and forces rapid automatic chip usage in battle when chips are in hand.
    /// - Cancelled cleanly by BugStop (`0x0803C392`), both in NC overview and in battle.
    /// - Preserved under Bug Style (`0x08007578..0x08007586` does not clear `0x1E`).
    /// - Even when misplaced, increments `auto_chip` (not `buster`).
    #[test]
    fn exe3_bustrmax_auto_chip_bug_and_bugstop() {
        use crate::testing::{PlacedProgram, program_colors, set_navicust};
        use saito_battle::battle::{Battle, TickEvents};
        use saito_battle::custom::FolderChip;
        use saito_battle::hand::ChipHand;
        use saito_battle::input::{PlayerTick, ScreenChoice};

        let content = crate::testing::exe3_content();
        let builds = Builds::of(&content, "exe3").unwrap();
        let base = builds.new_build(&content, "white").unwrap();

        let bustrmax = ids::entry(&content, "exe3", "navicust_programs", "bustrmax").unwrap();
        let bugstop = ids::entry(&content, "exe3", "navicust_programs", "bugstop").unwrap();
        let pink = program_colors(&content, bustrmax).iter().position(|c| *c == "pink").unwrap() as u8;
        let white = program_colors(&content, bugstop).iter().position(|c| *c == "white").unwrap() as u8;

        // 1. Legal BustrMAX on command line (compressed cross at x=2, y=2) without BugStop:
        //    NC overview reports `auto_chip` Lv 1 (and NOT `buster`), and `stats.auto_chip == true`.
        let mut with_max = base.clone();
        builds.take_preset(&content, &mut with_max, "style_type", "custom").unwrap();
        set_navicust(
            &content,
            &mut with_max,
            &[PlacedProgram { program: bustrmax, color: pink, x: 2, y: 2, rotation: 0, compressed: true }],
            0,
        );
        let ov_max = Checked::of(&content, "exe3", &with_max).overview(&content, &with_max).unwrap();
        assert!(
            ov_max.bugs.iter().any(|b| matches!(b, Bug::Named { key, extent: Extent::Level(1) } if key == "auto_chip")),
            "BustrMAX must show auto_chip Lv 1 bug in NC overview: {:?}",
            ov_max.bugs
        );
        assert!(
            !ov_max.bugs.iter().any(|b| matches!(b, Bug::Named { key, .. } if key == "buster")),
            "BustrMAX must not emit buster bug: {:?}",
            ov_max.bugs
        );
        let stats_max = crate::check::round_stats(&content, &Match { sides: [with_max.clone(), base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        assert_eq!(stats_max[0].game_stat(&content, "auto_chip"), Some(saito_content_api::FieldValue::Bool(true)));
        assert_eq!((stats_max[0].attack, stats_max[0].rapid, stats_max[0].charge), (4, 4, 4));

        // 2. Misplaced BustrMAX (off command line at x=2, y=1) still maps to `auto_chip`, never `buster`.
        let mut misplaced = with_max.clone();
        set_navicust(
            &content,
            &mut misplaced,
            &[PlacedProgram { program: bustrmax, color: pink, x: 2, y: 1, rotation: 0, compressed: true }],
            0,
        );
        let ov_mis = Checked::of(&content, "exe3", &misplaced).overview(&content, &misplaced).unwrap();
        assert!(
            ov_mis.bugs.iter().any(|b| matches!(b, Bug::Named { key, extent: Extent::Level(lv) } if key == "auto_chip" && *lv >= 2)),
            "misplaced BustrMAX should raise auto_chip level: {:?}",
            ov_mis.bugs
        );
        assert!(
            !ov_mis.bugs.iter().any(|b| matches!(b, Bug::Named { key, .. } if key == "buster")),
            "misplaced BustrMAX must not emit buster bug: {:?}",
            ov_mis.bugs
        );

        // 3. BustrMAX + BugStop on command line: BugStop cancels `auto_chip` completely.
        let mut with_stop = base.clone();
        builds.take_preset(&content, &mut with_stop, "style_type", "custom").unwrap();
        set_navicust(
            &content,
            &mut with_stop,
            &[
                PlacedProgram { program: bustrmax, color: pink, x: 2, y: 2, rotation: 0, compressed: true },
                PlacedProgram { program: bugstop, color: white, x: 4, y: 3, rotation: 0, compressed: true },
            ],
            0,
        );
        let ov_stop = Checked::of(&content, "exe3", &with_stop).overview(&content, &with_stop).unwrap();
        assert!(
            ov_stop.bugs.is_empty(),
            "BugStop must cancel BustrMAX auto_chip bug in overview: {:?}",
            ov_stop.bugs
        );
        let stats_stop = crate::check::round_stats(&content, &Match { sides: [with_stop.clone(), base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        assert_eq!(stats_stop[0].game_stat(&content, "auto_chip"), Some(saito_content_api::FieldValue::Bool(false)));

        // 4. Bug Style + BustrMAX (no BugStop): BugStyleBattleInit does NOT clear NaviStat 0x1E.
        let mut with_bug_style = base.clone();
        builds.take_preset(&content, &mut with_bug_style, "style_type", "bug").unwrap();
        set_navicust(
            &content,
            &mut with_bug_style,
            &[PlacedProgram { program: bustrmax, color: pink, x: 2, y: 2, rotation: 0, compressed: true }],
            0,
        );
        let b_bs = crate::check::set_up(&content, &Match { sides: [with_bug_style, base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        assert_eq!(
            b_bs.stats[0].game_stat(&content, "auto_chip"),
            Some(saito_content_api::FieldValue::Bool(true)),
            "Bug Style battle-start roll must not clear BustrMAX auto_chip"
        );

        // 5. In-battle verification: advance into active fighting with 3 Cannon chips in P0's hand
        //    and press ZERO buttons.
        let cannon = content.defs.chip_by_key("cannon").expect("exe3 cannon chip");
        let code = content.defs.chip(cannon).record.codes[0];
        let run_fight = |p0_side: &Side| -> (usize, u16, Vec<u32>) {
            let m = Match { sides: [p0_side.clone(), base.clone()], ..Match::empty(&content, "exe3").unwrap() };
            let mut b = Battle::new(m.round(&content, 1), content.clone());
            let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
            let idle = [PlayerTick::default(), PlayerTick::default()];
            let mut entered = false;
            for _ in 0..400 {
                b.tick(&[ok.clone(), ok.clone()], TickEvents::default());
                if !b.paused && b.round.battle_time > 15 {
                    b.tick(&idle, TickEvents::default());
                    entered = true;
                    break;
                }
            }
            assert!(entered, "failed to reach active fight phase");

            // Place 3 Cannon chips into side 0's hand.
            let mut hand = ChipHand::empty(&content);
            for i in 0..3 {
                hand.ids[i] = Some(cannon);
                hand.damage[i] = content.chip(cannon).damage;
                hand.selection[i] = Some(FolderChip::new(cannon, code));
            }
            b.hands[0] = hand;

            let p1 = b.player(1).expect("p1");
            let hp1_start = b.objects.get(p1).hp;
            let mut prev_cursor = b.hands[0].cursor;
            let mut fire_ticks = Vec::new();
            // Tick 120 frames with NO buttons pressed at all.
            for t in 0..120u32 {
                b.tick(&idle, TickEvents::default());
                if b.hands[0].cursor > prev_cursor {
                    fire_ticks.push(t);
                    prev_cursor = b.hands[0].cursor;
                }
            }
            let remaining = (b.hands[0].cursor as usize..5).filter(|&i| b.hands[0].ids[i].is_some()).count();
            let dmg = hp1_start.saturating_sub(b.objects.get(p1).hp);
            (remaining, dmg, fire_ticks)
        };

        let (rem_max, dmg_max, ticks_max) = run_fight(&with_max);
        assert_eq!(rem_max, 0, "BustrMAX auto_chip must rapidly consume all 3 chips without pressing A (remaining={rem_max}, ticks={ticks_max:?})");
        assert_eq!(ticks_max.len(), 3, "all 3 chips should auto-fire consecutively within 120t: {ticks_max:?}");
        assert!(dmg_max >= 40, "auto-fired Cannons should hit opponent (1st hits for 40 before mercy invuln), dealt {dmg_max}");

        let (rem_stop, dmg_stop, ticks_stop) = run_fight(&with_stop);
        assert_eq!(rem_stop, 3, "BugStop must prevent BustrMAX from auto-using chips (remaining={rem_stop})");
        assert!(ticks_stop.is_empty(), "BugStop must not auto-fire any chips: {ticks_stop:?}");
        assert_eq!(dmg_stop, 0, "BugStop must not deal chip damage with no inputs (dealt={dmg_stop})");
    }

    /// Full ROM-authentic EXE3 NaviCust compiler verification (`bn3.gba` `A6BE`):
    /// - Mutual-exclusion conflict groups (`0x0803B4C0`): multiple supports (`Beat + Rush`),
    ///   multiple stage setters (`SetGreen + SetIce`), multiple B+Left guards (`Block + Shield`).
    /// - Left-to-right Command Line execution (`0x0803B528` / `0x0803C75E`): rightmost single-slot
    ///   program wins when BugStop cancels the conflict bug; `overview` omits disabled/overridden entries.
    /// - All 4 inherent self-bugs (`0x0803B740`): `GigFldr1` (`panel_trail`), `DarkLcns` (`custom_down`),
    ///   cancelled by BugStop and preserved across Bug Style battle-start roll.
    /// - Reassigned EXE3 bug behaviors (`0x0803C3E8`): `panel` (own-cracked Lv1 / own-poison Lv2+),
    ///   `gauge` (`SlowGauge`), `weapon` (RockCube / Bubble / Taunt charge-shot override), `move` (`ShdwShoe`),
    ///   `encounter` (`SneakRun`), and `result` (`Collect`).
    #[test]
    fn exe3_navicust_conflict_groups_inherent_bugs_and_all_bug_types() {
        use crate::testing::{PlacedProgram, program_colors, set_navicust};
        use saito_battle::battle::{Battle, TickEvents};
        use saito_battle::field::PanelType;
        use saito_battle::input::{PlayerTick, ScreenChoice, keys};
        use saito_battle::object::Pool;
        use saito_battle::setup::GaugeSpeed;

        let content = crate::testing::exe3_content();
        let builds = Builds::of(&content, "exe3").unwrap();
        let base = builds.new_build(&content, "white").unwrap();

        let prog = |k: &str| ids::entry(&content, "exe3", "navicust_programs", k).unwrap();
        let col = |p, name: &str| program_colors(&content, p).iter().position(|c| *c == name).unwrap() as u8;
        let panel_id = |name: &str| {
            PanelType(content.rules().panels.names.iter().position(|n| n == name).unwrap() as u8)
        };
        let has_bug = |ov: &Overview, k: &str, min_lv: u8| {
            ov.bugs.iter().any(|b| matches!(b, Bug::Named { key, extent: Extent::Level(lv) } if key == k && *lv >= min_lv))
        };
        let has_ability = |ov: &Overview, p| ov.abilities.iter().any(|s| matches!(s, Source::Entry(e) if *e == p));

        let beat = prog("beat");
        let rush = prog("rush");
        let bugstop = prog("bugstop");
        let gigfldr1 = prog("gigfldr1");
        let darklcns = prog("darklcns");
        let setgreen = prog("setgreen");
        let setice = prog("setice");
        let setholy = prog("setholy");
        let fstgauge = prog("fstgauge");
        let brakchrg = prog("brakchrg");
        let weaplv_1 = prog("weaplv-1");
        let block = prog("block");
        let shield = prog("shield");
        let shdwshoe = prog("shdwshoe");
        let collect = prog("collect");
        let sneakrun = prog("sneakrun");

        // 1. Multiple supports (`Beat` + `Rush`) without BugStop -> conflict group 16 (`support` bug Lv 2):
        //    BOTH supports disabled in battle and omitted from NC overview.
        //    (Playable 5x5 board is x=1..5, y=1..5 with Command Line at y=3.)
        let mut multi_sup = base.clone();
        set_navicust(
            &content,
            &mut multi_sup,
            &[
                PlacedProgram { program: beat, color: col(beat, "white"), x: 2, y: 3, rotation: 0, compressed: true },
                PlacedProgram { program: rush, color: col(rush, "yellow"), x: 5, y: 3, rotation: 0, compressed: true },
            ],
            0,
        );
        let ov_sup = Checked::of(&content, "exe3", &multi_sup).overview(&content, &multi_sup).unwrap();
        assert!(has_bug(&ov_sup, "support", 2), "Beat + Rush must trigger support bug Lv2+: {:?}", ov_sup.bugs);
        assert!(!has_ability(&ov_sup, beat) && !has_ability(&ov_sup, rush), "disabled supports must be omitted from overview");
        let b_sup = crate::check::set_up(&content, &Match { sides: [multi_sup, base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        assert!(b_sup.stats[0].support.is_none(), "support bug must keep all supports disabled");

        // 2. Multiple supports WITH BugStop -> support bug cancelled, rightmost support on Command Line wins.
        let mut rush_wins = base.clone();
        set_navicust(
            &content,
            &mut rush_wins,
            &[
                PlacedProgram { program: bugstop, color: col(bugstop, "white"), x: 2, y: 4, rotation: 0, compressed: true },
                PlacedProgram { program: beat, color: col(beat, "white"), x: 3, y: 3, rotation: 0, compressed: true },
                PlacedProgram { program: rush, color: col(rush, "yellow"), x: 5, y: 3, rotation: 0, compressed: true },
            ],
            0,
        );
        let ov_rw = Checked::of(&content, "exe3", &rush_wins).overview(&content, &rush_wins).unwrap();
        assert!(ov_rw.bugs.is_empty(), "BugStop cancels support conflict bug: {:?}", ov_rw.bugs);
        assert!(has_ability(&ov_rw, rush) && !has_ability(&ov_rw, beat), "rightmost Rush must be the sole active support");
        let b_rw = crate::check::set_up(&content, &Match { sides: [rush_wins, base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        assert_eq!(
            b_rw.stats[0].support,
            Some(saito_battle::setup::Supports { rush: true, beat: false, tango: false }),
            "rightmost Rush must compile into stats.support"
        );

        let mut beat_wins = base.clone();
        set_navicust(
            &content,
            &mut beat_wins,
            &[
                PlacedProgram { program: bugstop, color: col(bugstop, "white"), x: 2, y: 4, rotation: 0, compressed: true },
                PlacedProgram { program: rush, color: col(rush, "yellow"), x: 2, y: 3, rotation: 0, compressed: true },
                PlacedProgram { program: beat, color: col(beat, "white"), x: 4, y: 3, rotation: 0, compressed: true },
            ],
            0,
        );
        let ov_bw = Checked::of(&content, "exe3", &beat_wins).overview(&content, &beat_wins).unwrap();
        assert!(ov_bw.bugs.is_empty(), "BugStop cancels support conflict bug: {:?}", ov_bw.bugs);
        assert!(has_ability(&ov_bw, beat) && !has_ability(&ov_bw, rush), "rightmost Beat must be the sole active support");
        let b_bw = crate::check::set_up(&content, &Match { sides: [beat_wins, base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        assert_eq!(
            b_bw.stats[0].support,
            Some(saito_battle::setup::Supports { rush: false, beat: true, tango: false }),
            "rightmost Beat must compile into stats.support"
        );

        // 3. Inherent self-bugs (`0x0803B740`): GigFldr1 (`panel_trail`) & DarkLcns (`custom_down`),
        //    cancelled by BugStop and preserved under Bug Style.
        let mut giga_side = base.clone();
        builds.take_preset(&content, &mut giga_side, "style_type", "bug").unwrap();
        set_navicust(
            &content,
            &mut giga_side,
            &[PlacedProgram { program: gigfldr1, color: col(gigfldr1, "purple"), x: 3, y: 3, rotation: 0, compressed: true }],
            0,
        );
        let ov_giga = Checked::of(&content, "exe3", &giga_side).overview(&content, &giga_side).unwrap();
        assert!(has_bug(&ov_giga, "panel_trail", 1), "GigFldr1 must emit inherent panel_trail bug: {:?}", ov_giga.bugs);
        let mut b_giga = crate::check::set_up(&content, &Match { sides: [giga_side.clone(), base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        b_giga.tick(&Default::default(), Default::default());
        assert_eq!(b_giga.stats[0].bugs.panel_trail_kind, 4, "GigFldr1 sets poison panel trail (4) even under Bug Style");

        set_navicust(
            &content,
            &mut giga_side,
            &[
                PlacedProgram { program: gigfldr1, color: col(gigfldr1, "purple"), x: 3, y: 3, rotation: 0, compressed: true },
                PlacedProgram { program: bugstop, color: col(bugstop, "white"), x: 2, y: 4, rotation: 0, compressed: true },
            ],
            0,
        );
        let ov_giga_stop = Checked::of(&content, "exe3", &giga_side).overview(&content, &giga_side).unwrap();
        assert_eq!(ov_giga_stop.bugs, [Bug::From(Source::Named("style.bug_drawbacks".into()))], "BugStop cancels GigFldr1 inherent bug while Bug Style's innate random bug stays");
        let stats_giga_stop = crate::check::round_stats(&content, &Match { sides: [giga_side, base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        assert_eq!(stats_giga_stop[0].bugs.panel_trail_kind, 0xFF, "BugStop clears GigFldr1 poison trail");

        let mut dark_side = base.clone();
        builds.take_preset(&content, &mut dark_side, "style_type", "bug").unwrap();
        set_navicust(
            &content,
            &mut dark_side,
            &[PlacedProgram { program: darklcns, color: col(darklcns, "dark"), x: 3, y: 3, rotation: 0, compressed: true }],
            0,
        );
        let ov_dark = Checked::of(&content, "exe3", &dark_side).overview(&content, &dark_side).unwrap();
        assert!(has_bug(&ov_dark, "custom_down", 1), "DarkLcns must emit inherent custom_down bug: {:?}", ov_dark.bugs);
        let mut b_dark = crate::check::set_up(&content, &Match { sides: [dark_side.clone(), base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        b_dark.tick(&Default::default(), Default::default());
        assert_eq!(b_dark.stats[0].custom_level, 4, "DarkLcns reduces custom_level by 1 even under Bug Style");

        set_navicust(
            &content,
            &mut dark_side,
            &[
                PlacedProgram { program: darklcns, color: col(darklcns, "dark"), x: 3, y: 3, rotation: 0, compressed: true },
                PlacedProgram { program: bugstop, color: col(bugstop, "white"), x: 2, y: 4, rotation: 0, compressed: true },
            ],
            0,
        );
        let ov_dark_stop = Checked::of(&content, "exe3", &dark_side).overview(&content, &dark_side).unwrap();
        assert_eq!(ov_dark_stop.bugs, [Bug::From(Source::Named("style.bug_drawbacks".into()))], "BugStop cancels DarkLcns inherent bug while Bug Style's innate random bug stays");
        let stats_dark_stop = crate::check::round_stats(&content, &Match { sides: [dark_side, base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        assert_eq!(stats_dark_stop[0].custom_level, 5, "BugStop restores custom_level to 5");

        // 4. Panel bug (`0x0803C554`): Lv 1 cracks own 9 panels; Lv 2+ poisons own 9 panels;
        //    with BugStop, rightmost Set* wins across the whole field.
        let mut set_lv1 = base.clone();
        builds.take_preset(&content, &mut set_lv1, "style_type", "team").unwrap();
        set_navicust(
            &content,
            &mut set_lv1,
            &[PlacedProgram { program: setgreen, color: col(setgreen, "green"), x: 2, y: 1, rotation: 1, compressed: true }],
            0,
        );
        let ov_p1 = Checked::of(&content, "exe3", &set_lv1).overview(&content, &set_lv1).unwrap();
        assert!(has_bug(&ov_p1, "panel", 1) && !has_ability(&ov_p1, setgreen), "misplaced SetGreen triggers panel Lv1: {:?}", ov_p1.bugs);
        let mut b_p1 = crate::check::set_up(&content, &Match { sides: [set_lv1, base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        b_p1.tick(&Default::default(), Default::default());
        assert_eq!(b_p1.field.panel(1, 1).unwrap().kind, panel_id("cracked"), "panel bug Lv1 cracks own panels");
        assert_eq!(b_p1.field.panel(4, 1).unwrap().kind, panel_id("normal"), "panel bug Lv1 leaves opponent panels normal");

        let mut set_lv2 = base.clone();
        builds.take_preset(&content, &mut set_lv2, "style_type", "team").unwrap();
        set_navicust(
            &content,
            &mut set_lv2,
            &[
                PlacedProgram { program: setgreen, color: col(setgreen, "green"), x: 2, y: 3, rotation: 0, compressed: true },
                PlacedProgram { program: setice, color: col(setice, "green"), x: 4, y: 3, rotation: 0, compressed: true },
            ],
            0,
        );
        let ov_p2 = Checked::of(&content, "exe3", &set_lv2).overview(&content, &set_lv2).unwrap();
        assert!(has_bug(&ov_p2, "panel", 2) && !has_ability(&ov_p2, setgreen) && !has_ability(&ov_p2, setice));
        let mut b_p2 = crate::check::set_up(&content, &Match { sides: [set_lv2, base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        b_p2.tick(&Default::default(), Default::default());
        assert_eq!(b_p2.field.panel(1, 1).unwrap().kind, panel_id("poison"), "panel bug Lv2+ poisons own panels");
        assert_eq!(b_p2.field.panel(4, 1).unwrap().kind, panel_id("normal"), "panel bug Lv2+ leaves opponent panels normal");

        let mut set_stop = base.clone();
        builds.take_preset(&content, &mut set_stop, "style_type", "team").unwrap();
        set_navicust(
            &content,
            &mut set_stop,
            &[
                PlacedProgram { program: bugstop, color: col(bugstop, "white"), x: 2, y: 3, rotation: 0, compressed: true },
                PlacedProgram { program: setgreen, color: col(setgreen, "green"), x: 2, y: 2, rotation: 0, compressed: true },
                PlacedProgram { program: setice, color: col(setice, "green"), x: 4, y: 3, rotation: 0, compressed: true },
            ],
            0,
        );
        let ov_ps = Checked::of(&content, "exe3", &set_stop).overview(&content, &set_stop).unwrap();
        assert!(ov_ps.bugs.is_empty() && has_ability(&ov_ps, setice) && !has_ability(&ov_ps, setgreen));
        let mut b_ps = crate::check::set_up(&content, &Match { sides: [set_stop, base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        b_ps.tick(&Default::default(), Default::default());
        assert_eq!(b_ps.field.panel(1, 1).unwrap().kind, panel_id("ice"), "rightmost SetIce wins with BugStop");
        assert_eq!(b_ps.field.panel(4, 1).unwrap().kind, panel_id("ice"), "SetIce applies to full field");

        // 4b. SetHoly (`0x19`) applies ONLY to owner's side; when both sides bring a stage setter
        //     (`A6BE 0x08006C92..0x08006CA0`), both downgrade to own-side-only (SetHoly vs SetIce -> own Holy / opp Ice).
        let mut holy_side = base.clone();
        builds.take_preset(&content, &mut holy_side, "style_type", "team").unwrap();
        set_navicust(
            &content,
            &mut holy_side,
            &[PlacedProgram { program: setholy, color: col(setholy, "green"), x: 3, y: 3, rotation: 0, compressed: true }],
            0,
        );
        let mut b_holy = crate::check::set_up(&content, &Match { sides: [holy_side.clone(), base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        b_holy.tick(&Default::default(), Default::default());
        for y in 1..=3 {
            for x in 1..=3 {
                assert_eq!(b_holy.field.panel(x, y).unwrap().kind, panel_id("holy"), "SetHoly must turn own ({x},{y}) holy");
            }
            for x in 4..=6 {
                assert_eq!(b_holy.field.panel(x, y).unwrap().kind, panel_id("normal"), "SetHoly must NOT turn opponent ({x},{y}) holy");
            }
        }

        let mut ice_side = base.clone();
        builds.take_preset(&content, &mut ice_side, "style_type", "team").unwrap();
        set_navicust(
            &content,
            &mut ice_side,
            &[PlacedProgram { program: setice, color: col(setice, "green"), x: 3, y: 3, rotation: 0, compressed: true }],
            0,
        );
        let mut b_both = crate::check::set_up(&content, &Match { sides: [holy_side, ice_side], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        b_both.tick(&Default::default(), Default::default());
        assert_eq!(b_both.field.panel(1, 1).unwrap().kind, panel_id("holy"), "PvP SetHoly vs SetIce keeps side 0 holy");
        assert_eq!(b_both.field.panel(4, 1).unwrap().kind, panel_id("ice"), "PvP SetHoly vs SetIce restricts side 1 SetIce to own side");

        // 5. FstGauge bug (`0x0803C57C`): slows Custom Gauge to SlowGauge and omits FstGauge from overview.
        let mut gauge_side = base.clone();
        set_navicust(
            &content,
            &mut gauge_side,
            &[PlacedProgram { program: fstgauge, color: col(fstgauge, "pink"), x: 3, y: 1, rotation: 1, compressed: true }],
            0,
        );
        let ov_g = Checked::of(&content, "exe3", &gauge_side).overview(&content, &gauge_side).unwrap();
        assert!(has_bug(&ov_g, "gauge", 1) && !has_ability(&ov_g, fstgauge), "misplaced FstGauge triggers gauge bug: {:?}", ov_g.bugs);
        let stats_g = crate::check::round_stats(&content, &Match { sides: [gauge_side, base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        assert_eq!(stats_g[0].gauge_speed, GaugeSpeed::Slow, "gauge bug forces SlowGauge");

        // 6. Weapon bug (`0x0803C624` / `0x080B5544`): Lv1 RockCube, Lv2 Bubble, Lv3 Taunt, overriding elemental Style charge.
        let mut wbug1 = base.clone();
        builds.take_preset(&content, &mut wbug1, "style_type", "guts").unwrap();
        builds.take_preset(&content, &mut wbug1, "style_element", "heat").unwrap();
        set_navicust(
            &content,
            &mut wbug1,
            &[PlacedProgram { program: brakchrg, color: col(brakchrg, "orange"), x: 2, y: 1, rotation: 1, compressed: true }],
            0,
        );
        let ov_w1 = Checked::of(&content, "exe3", &wbug1).overview(&content, &wbug1).unwrap();
        assert!(has_bug(&ov_w1, "weapon", 1), "misplaced BrakChrg triggers weapon Lv1: {:?}", ov_w1.bugs);
        let stats_w1 = crate::check::round_stats(&content, &Match { sides: [wbug1.clone(), base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        assert_eq!(content.defs.weapon(stats_w1[0].weapons.charge_shot.unwrap()).key, "megaman/charged-shot/bug-rock-cube");

        // Verify Lv1 weapon bug actually spawns a RockCube in battle when charged and released!
        let m_cube = Match { sides: [wbug1, base.clone()], ..Match::empty(&content, "exe3").unwrap() };
        let mut b_cube = Battle::new(m_cube.round(&content, 1), content.clone());
        let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
        for _ in 0..400 {
            b_cube.tick(&[ok.clone(), ok.clone()], TickEvents::default());
            if !b_cube.paused && b_cube.round.battle_time > 15 {
                break;
            }
        }
        let hold_b = PlayerTick { held: keys::B, ..Default::default() };
        for _ in 0..210 {
            b_cube.tick(&[hold_b.clone(), PlayerTick::default()], TickEvents::default());
        }
        for _ in 0..20 {
            b_cube.tick(&[PlayerTick::default(), PlayerTick::default()], TickEvents::default());
        }
        let spawned_cube = b_cube
            .objects
            .in_order()
            .any(|r| r.pool == Pool::Attack && b_cube.local_kind_key(r) == "rockcube/rock");
        assert!(spawned_cube, "weapon bug Lv1 charged shot must spawn a RockCube obstacle in battle");

        let mut wbug2 = base.clone();
        set_navicust(
            &content,
            &mut wbug2,
            &[
                PlacedProgram { program: brakchrg, color: col(brakchrg, "orange"), x: 2, y: 1, rotation: 1, compressed: true },
                PlacedProgram { program: weaplv_1, color: col(weaplv_1, "white"), x: 2, y: 3, rotation: 0, compressed: false },
            ],
            0,
        );
        let stats_w2 = crate::check::round_stats(&content, &Match { sides: [wbug2.clone(), base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        assert_eq!(content.defs.weapon(stats_w2[0].weapons.charge_shot.unwrap()).key, "megaman/charged-shot/bug-bubble");

        // Verify Lv2 weapon bug (Bubble) executes cleanly in battle when charged and released.
        let m_bub = Match { sides: [wbug2, base.clone()], ..Match::empty(&content, "exe3").unwrap() };
        let mut b_bub = Battle::new(m_bub.round(&content, 1), content.clone());
        for _ in 0..400 {
            b_bub.tick(&[ok.clone(), ok.clone()], TickEvents::default());
            if !b_bub.paused && b_bub.round.battle_time > 15 {
                break;
            }
        }
        for _ in 0..115 {
            b_bub.tick(&[hold_b.clone(), PlayerTick::default()], TickEvents::default());
        }
        for _ in 0..20 {
            b_bub.tick(&[PlayerTick::default(), PlayerTick::default()], TickEvents::default());
        }

        let mut wbug3 = base.clone();
        set_navicust(
            &content,
            &mut wbug3,
            &[
                PlacedProgram { program: weaplv_1, color: col(weaplv_1, "white"), x: 2, y: 3, rotation: 0, compressed: false },
                PlacedProgram { program: weaplv_1, color: col(weaplv_1, "white"), x: 2, y: 2, rotation: 0, compressed: false },
            ],
            0,
        );
        let stats_w3 = crate::check::round_stats(&content, &Match { sides: [wbug3, base.clone()], ..Match::empty(&content, "exe3").unwrap() }).unwrap();
        assert_eq!(content.defs.weapon(stats_w3[0].weapons.charge_shot.unwrap()).key, "megaman/charged-shot/bug-taunt");

        // 7. Block + Shield conflict (group 5 -> move bug), ShdwShoe (`move`), SneakRun (`encounter`), Collect (`result`).
        let mut guards_conflict = base.clone();
        builds.take_preset(&content, &mut guards_conflict, "style_type", "custom").unwrap();
        set_navicust(
            &content,
            &mut guards_conflict,
            &[
                PlacedProgram { program: block, color: col(block, "blue"), x: 2, y: 3, rotation: 0, compressed: true },
                PlacedProgram { program: shield, color: col(shield, "blue"), x: 5, y: 3, rotation: 0, compressed: true },
            ],
            0,
        );
        let ov_gc = Checked::of(&content, "exe3", &guards_conflict).overview(&content, &guards_conflict).unwrap();
        assert!(has_bug(&ov_gc, "move", 2), "Block + Shield must trigger conflict group 5 move bug Lv2+: {:?}", ov_gc.bugs);
        assert!(has_ability(&ov_gc, shield) && !has_ability(&ov_gc, block), "rightmost Shield wins back_special slot");

        let mut shdw_side = base.clone();
        builds.take_preset(&content, &mut shdw_side, "style_type", "guts").unwrap();
        set_navicust(
            &content,
            &mut shdw_side,
            &[PlacedProgram { program: shdwshoe, color: col(shdwshoe, "red"), x: 2, y: 2, rotation: 0, compressed: true }],
            0,
        );
        let ov_shdw = Checked::of(&content, "exe3", &shdw_side).overview(&content, &shdw_side).unwrap();
        assert!(has_bug(&ov_shdw, "move", 1) && !has_bug(&ov_shdw, "panel", 1), "ShdwShoe bug must be move, not panel: {:?}", ov_shdw.bugs);

        let mut enc_side = base.clone();
        set_navicust(
            &content,
            &mut enc_side,
            &[PlacedProgram { program: sneakrun, color: col(sneakrun, "yellow"), x: 2, y: 2, rotation: 0, compressed: true }],
            0,
        );
        let ov_enc = Checked::of(&content, "exe3", &enc_side).overview(&content, &enc_side).unwrap();
        assert!(has_bug(&ov_enc, "encounter", 1), "SneakRun bug must be encounter: {:?}", ov_enc.bugs);

        let mut res_side = base.clone();
        set_navicust(
            &content,
            &mut res_side,
            &[
                PlacedProgram { program: collect, color: col(collect, "pink"), x: 3, y: 3, rotation: 0, compressed: true },
                PlacedProgram { program: weaplv_1, color: col(weaplv_1, "pink"), x: 3, y: 1, rotation: 0, compressed: false },
            ],
            0,
        );
        let ov_res = Checked::of(&content, "exe3", &res_side).overview(&content, &res_side).unwrap();
        assert!(has_bug(&ov_res, "result", 1), "Collect same-color adjacency must trigger result bug: {:?}", ov_res.bugs);
    }

    /// S-210: EXE3 NaviCust `Reg+5` (`reg-5`, A6BE 0x0803CBB8..0x0803CBD8) adds +5 MB on top of
    /// 50 MB base regular memory (capped at 99 MB, not 50 MB) and allows a 55 MB regular chip.
    #[test]
    fn exe3_navicust_reg5_raises_regular_memory_above_50() {
        use crate::testing::{PlacedProgram, program_colors, set_navicust};
        let content = crate::testing::exe3_content();
        let builds = Builds::of(&content, "exe3").unwrap();
        let base = builds.new_build(&content, "white").unwrap();
        let reg5 = ids::entry(&content, "exe3", "navicust_programs", "reg-5").unwrap();
        let col = |name: &str| program_colors(&content, reg5).iter().position(|c| *c == name).unwrap() as u8;

        // 1x Reg+5 off the Command Line (plus part, y=1 on 5x5 board x=1..5, y=1..5): 50 + 5 = 55 MB.
        let mut one = base.clone();
        set_navicust(
            &content,
            &mut one,
            &[PlacedProgram { program: reg5, color: col("white"), x: 3, y: 1, rotation: 0, compressed: false }],
            0,
        );
        let mut checked_one = Checked::of(&content, "exe3", &one);
        assert!(checked_one.problems.is_empty(), "Reg+5 off command line must validate cleanly: {:?}", checked_one.problems);
        let ov_one = checked_one.overview(&content, &one).unwrap();
        assert_eq!(ov_one.regular_memory, Stat { base: 50, value: 55 }, "1x Reg+5 must raise regular memory to 55 MB");

        // 2x Reg+5 off the Command Line (different colors): 50 + 10 = 60 MB.
        let mut two = base.clone();
        set_navicust(
            &content,
            &mut two,
            &[
                PlacedProgram { program: reg5, color: col("white"), x: 3, y: 1, rotation: 0, compressed: false },
                PlacedProgram { program: reg5, color: col("pink"), x: 3, y: 2, rotation: 0, compressed: false },
            ],
            0,
        );
        let ov_two = Checked::of(&content, "exe3", &two).overview(&content, &two).unwrap();
        assert_eq!(ov_two.regular_memory, Stat { base: 50, value: 60 }, "2x Reg+5 must stack to 60 MB");
    }

    /// S-225: SP navis (EXE4/5/6), EXE4 RedSun/BlueMoon, EXE5 DjangoSP, and
    /// EXE2 Darkness resolve to their max/default attack power, while dynamic
    /// in-battle variable-damage chips (EXE4/5 DS navis, EXE5 RollSP, Muramasa,
    /// CustSwrd, NumbrBl, CusVolt, EXE3 OldWood) display as `???`.
    #[test]
    fn s225_chip_attack_resolves_sp_max_and_variable_question_marks() {
        // EXE6: all 18 SP navis show max damage (with or without `Given`), variable chips show `???`.
        {
            let content = exe6_content();
            let builds = Builds::of(&content, "exe6").unwrap();
            let side = builds.new_build(&content, "gregar").unwrap();
            let checked = Checked::of(&content, "exe6", &side);
            let given = checked.given();
            let chip = |key: &str| ids::chip(&content, "exe6", key).unwrap();

            for (key, expected) in [("heatman-sp", 260), ("elecman-sp", 210), ("protomn-sp", 290), ("colonel-sp", 300), ("count-sp", 50)] {
                assert_eq!(chip_attack(&content, given, chip(key)), ChipAttack::Fixed(expected), "exe6 {key} with given");
                assert_eq!(chip_attack(&content, None, chip(key)), ChipAttack::Fixed(expected), "exe6 {key} fallback");
            }
            for key in ["muramasa", "numbrbl"] {
                assert_eq!(chip_attack(&content, given, chip(key)), ChipAttack::Variable, "exe6 {key}");
                assert_eq!(chip_attack(&content, given, chip(key)).display().as_deref(), Some("???"));
            }
            assert_eq!(chip_attack(&content, given, chip("invisibl")), ChipAttack::None);
            assert_eq!(chip_attack(&content, given, chip("invisibl")).display(), None);
        }

        // EXE5: deletion-time SP navis show max damage; RollSP, DS navis, and dynamic chips show `???`;
        // Django/DjangoSP/DjangoDS omit `HAS_DAMAGE`/`DAMAGE_SHOWN_VARIABLE` (BRBE 0x0812304C) and show none.
        {
            let content = exe5_content();
            let builds = Builds::of(&content, "exe5").unwrap();
            let side = builds.new_build(&content, "protoman").unwrap();
            let checked = Checked::of(&content, "exe5", &side);
            let given = checked.given();
            let chip = |key: &str| ids::chip(&content, "exe5", key).unwrap();

            for (key, expected) in [("protomn-sp", 250), ("colonel-sp", 300), ("knigtmn-sp", 320)] {
                assert_eq!(chip_attack(&content, given, chip(key)), ChipAttack::Fixed(expected), "exe5 {key} with given");
                assert_eq!(chip_attack(&content, None, chip(key)), ChipAttack::Fixed(expected), "exe5 {key} fallback");
            }
            for key in ["roll-sp", "roll-ds", "protomn-ds", "colonel-ds", "muramasa", "custswrd", "cusvolt1", "numbrbl"] {
                assert_eq!(chip_attack(&content, given, chip(key)), ChipAttack::Variable, "exe5 {key}");
            }
            for key in ["django", "django-sp", "django-ds"] {
                assert_eq!(chip_attack(&content, given, chip(key)), ChipAttack::None, "exe5 {key}");
            }
        }

        // EXE4: SP navis + RedSun/BlueMoon show max damage; DS navis and dynamic chips show `???`.
        {
            let content = exe4_content();
            let builds = Builds::of(&content, "exe4").unwrap();
            let side = builds.new_build(&content, "redsun").unwrap();
            let checked = Checked::of(&content, "exe4", &side);
            let given = checked.given();
            let chip = |key: &str| ids::chip(&content, "exe4", key).unwrap();

            for (key, expected) in [("protom-sp", 240), ("roll-sp", 80)] {
                assert_eq!(chip_attack(&content, given, chip(key)), ChipAttack::Fixed(expected), "exe4 {key} with given");
                assert_eq!(chip_attack(&content, None, chip(key)), ChipAttack::Fixed(expected), "exe4 {key} fallback");
            }
            assert_eq!(chip_attack(&content, given, chip("redsun")), ChipAttack::Fixed(500));
            assert_eq!(chip_attack(&content, given, chip("bluemoon")), ChipAttack::Fixed(600));
            for key in ["protom-ds", "roll-ds", "muramasa", "custswrd", "numbrbl1"] {
                assert_eq!(chip_attack(&content, given, chip(key)), ChipAttack::Variable, "exe4 {key}");
            }
        }

        // EXE3: OldWood, Muramasa, CustSwrd show `???`.
        {
            let content = crate::testing::exe3_content();
            let chip = |key: &str| ids::chip(&content, "exe3", key).unwrap();
            for key in ["oldwood", "muramasa", "custswrd"] {
                assert_eq!(chip_attack(&content, None, chip(key)), ChipAttack::Variable, "exe3 {key}");
            }
        }

        // EXE2: Darkness PA shows 3000 via `Given`, Muramasa & CustSwrd show `???`.
        {
            let content = crate::testing::exe2_content();
            let side = Side::fresh(&content, "exe2").unwrap();
            let checked = Checked::of(&content, "exe2", &side);
            let given = checked.given();
            let chip = |key: &str| ids::chip(&content, "exe2", key).unwrap();
            assert_eq!(chip_attack(&content, given, chip("darkness")), ChipAttack::Fixed(3000));
            for key in ["muramasa", "custswrd"] {
                assert_eq!(chip_attack(&content, given, chip(key)), ChipAttack::Variable, "exe2 {key}");
            }
        }

        // Ordering: Fixed (descending) > Variable (`???`) > None.
        assert!(ChipAttack::Fixed(300) > ChipAttack::Fixed(260));
        assert!(ChipAttack::Fixed(10) > ChipAttack::Variable);
        assert!(ChipAttack::Variable > ChipAttack::None);
    }

    /// S-299: EXE1 Armors and EXE2/EXE3 Styles list their innate passive abilities
    /// in the build overview's `abilities` (resolved from each game's `abilities`
    /// locale table), reflect Guts/HubStyle 2x buster attack in `attack`, and show
    /// style stat changes as `added` deltas against the Normal-style baseline.
    #[test]
    fn s299_exe123_style_and_armor_overview_abilities_and_stat_deltas() {
        let named = |k: &str| Source::Named(k.to_string());

        // EXE1 Armors.
        {
            let content = Arc::new(crate::testing::defined(&["exe1"]).unwrap());
            let mut side = Side::fresh(&content, "exe1").unwrap();
            let ov = |s: &Side| Checked::of(&content, "exe1", s).overview(&content, s).unwrap();
            assert_eq!(ov(&side).abilities, Vec::new());
            for armor in ["heat", "aqua", "wood"] {
                side.set_fact(&content, "armor", &[Fact::Name(armor)]).unwrap();
                let key = format!("armor.{armor}");
                assert_eq!(ov(&side).abilities, [named(&key)]);
                assert!(content.strings.text(ABILITIES_TABLE, &key).is_some(), "exe1 missing locale for {key}");
            }
        }

        // EXE2 Styles.
        {
            let content = crate::testing::exe2_content();
            let base_side = Side::fresh(&content, "exe2").unwrap();
            let ov_style = |st: &str, el: &str| {
                let mut side = base_side.clone();
                side.set_fact(&content, "style_type", &[Fact::Name(st)]).unwrap();
                side.set_fact(&content, "style_element", &[Fact::Name(el)]).unwrap();
                let o = Checked::of(&content, "exe2", &side).overview(&content, &side).unwrap();
                for src in &o.abilities {
                    if let Source::Named(k) = src {
                        assert!(content.strings.text(ABILITIES_TABLE, k).is_some(), "exe2 missing locale for {k}");
                    }
                }
                o
            };
            let norm = ov_style("normal", "null");
            assert_eq!(norm.abilities, Vec::new());
            assert_eq!(norm.attack.added(), 0);

            let guts = ov_style("guts", "elec");
            assert_eq!(guts.attack, Stat { base: norm.attack.base, value: norm.attack.base * 2 });
            assert_eq!(guts.rapid, Stat { base: norm.rapid.base, value: 1 });
            assert_eq!(guts.abilities, [named("style.buster_2x"), named("style.rapid_1"), named("style.super_armor")]);

            let cust = ov_style("custom", "aqua");
            assert_eq!(cust.custom, Stat { base: 5, value: 7 });
            assert_eq!(cust.abilities, Vec::new());

            let team = ov_style("team", "wood");
            assert_eq!((team.mega, team.giga), (Stat { base: 5, value: 8 }, Stat { base: 5, value: 8 }));
            assert_eq!(team.abilities, Vec::new());

            let shield = ov_style("shield", "heat");
            assert_eq!(shield.abilities, [named("style.first_barrier"), named("style.back_shield")]);

            let hub = ov_style("hub", "null");
            assert_eq!(hub.hp, Stat { base: norm.hp.base, value: norm.hp.base / 2 });
            assert_eq!(hub.attack, Stat { base: norm.attack.base, value: norm.attack.base * 2 });
            assert_eq!(hub.custom, Stat { base: 5, value: 10 });
            assert_eq!((hub.mega, hub.giga), (Stat { base: 5, value: 8 }, Stat { base: 5, value: 8 }));
            assert_eq!(
                hub.abilities,
                [named("style.buster_2x"), named("style.rapid_1"), named("style.super_armor"), named("style.first_barrier"), named("style.back_shield")]
            );
        }

        // EXE3 Styles.
        {
            let content = crate::testing::exe3_content();
            let base_side = Side::fresh(&content, "exe3").unwrap();
            let ov_style = |st: &str, el: &str| {
                let mut side = base_side.clone();
                side.set_fact(&content, "style_type", &[Fact::Name(st)]).unwrap();
                side.set_fact(&content, "style_element", &[Fact::Name(el)]).unwrap();
                let o = Checked::of(&content, "exe3", &side).overview(&content, &side).unwrap();
                for src in &o.abilities {
                    if let Source::Named(k) = src {
                        assert!(content.strings.text(ABILITIES_TABLE, k).is_some(), "exe3 missing locale for {k}");
                    }
                }
                o
            };
            let norm = ov_style("normal", "null");
            assert_eq!(norm.abilities, Vec::new());

            let guts = ov_style("guts", "heat");
            assert_eq!(guts.attack, Stat { base: norm.attack.base, value: norm.attack.base * 2 });
            assert_eq!(guts.abilities, [named("style.buster_2x"), named("style.guts_machine_gun")]);

            let cust = ov_style("custom", "aqua");
            assert_eq!(cust.custom, Stat { base: 5, value: 6 });
            assert_eq!(cust.abilities, Vec::new());

            let team = ov_style("team", "wood");
            assert_eq!(team.mega, Stat { base: 5, value: 6 });
            assert_eq!(team.abilities, Vec::new());

            let shield = ov_style("shield", "elec");
            assert_eq!(shield.abilities, [named("style.first_barrier")]);

            let ground = ov_style("ground", "heat");
            assert_eq!(ground.abilities, [named("style.charge_crack")]);

            let shadow = ov_style("shadow", "aqua");
            assert_eq!(shadow.abilities, [named("style.charge_invis")]);

            let bug = ov_style("bug", "elec");
            assert_eq!(bug.abilities, [named("style.bug_perks")]);
            assert_eq!(bug.bugs, [Bug::From(named("style.bug_drawbacks"))]);
            assert!(content.strings.text(ABILITIES_TABLE, "style.bug_drawbacks").is_some(), "exe3 missing locale for style.bug_drawbacks");
            assert_eq!(guts.b_button, Some(named("b_button.guts_machine_gun")));
            assert_eq!(guts.charge_shot, Some(named("charge_shot.heat")));
            assert_eq!(shadow.charge_shot, Some(named("charge_shot.shadow")));
        }

        // Weapon summary across EXE1, EXE2, EXE5, EXE6 (Charge Shot, B Button, B+Back).
        {
            let content = Arc::new(crate::testing::defined(&["exe1"]).unwrap());
            let side = Side::fresh(&content, "exe1").unwrap();
            let o = Checked::of(&content, "exe1", &side).overview(&content, &side).unwrap();
            assert_eq!(o.charge_shot, Some(named("charge_shot.buster")));
            assert_eq!((o.b_button, o.back_special), (None, None));
        }
        {
            let content = crate::testing::exe2_content();
            let mut side = Side::fresh(&content, "exe2").unwrap();
            side.set_fact(&content, "style_type", &[Fact::Name("shield")]).unwrap();
            side.set_fact(&content, "style_element", &[Fact::Name("aqua")]).unwrap();
            let o = Checked::of(&content, "exe2", &side).overview(&content, &side).unwrap();
            assert_eq!(o.charge_shot, Some(named("charge_shot.aqua")));
            assert_eq!(o.back_special, Some(named("back_special.shield")));
        }
        {
            let content = exe6_content();
            let builds = Builds::of(&content, "exe6").unwrap();
            let mut side = builds.new_build(&content, "falzar").unwrap();
            set_navicust(&content, &mut side, &[], 2);
            let o = Checked::of(&content, "exe6", &side).overview(&content, &side).unwrap();
            assert_eq!(o.charge_shot, Some(named("charge_shot.buster")));
            assert_eq!((o.b_button, o.back_special), (None, None));

            // Patch card overrides Charge Shot, B Button, and B+Back.
            side.set_fact(&content, "patch_cards", &patch_cards(&content, "exe6", "canodumb, mettfire, metrid")).unwrap();
            let o = Checked::of(&content, "exe6", &side).overview(&content, &side).unwrap();
            let card = |name: &str| ids::entry(&content, "exe6", "patch_cards", name).unwrap();
            assert!(matches!(o.charge_shot, Some(Source::Effect(h, _)) if h == card("canodumb")), "{:?}", o.charge_shot);
            assert!(matches!(o.b_button, Some(Source::Effect(h, _)) if h == card("mettfire")), "{:?}", o.b_button);
            assert!(matches!(o.back_special, Some(Source::Effect(h, _)) if h == card("metrid")), "{:?}", o.back_special);

            // ColorMan's back_special(nil) clears B+Back.
            side.set_fact(&content, "patch_cards", &patch_cards(&content, "exe6", "metrid, colorman")).unwrap();
            let o = Checked::of(&content, "exe6", &side).overview(&content, &side).unwrap();
            assert_eq!(o.back_special, None);

            // Link Navi TenguMan reports its own Charge Shot and B+Back.
            let mut tengu = builds.new_build(&content, "falzar").unwrap();
            builds.set_navi(&content, &mut tengu, ids::navi(&content, "exe6", "tenguman").unwrap()).unwrap();
            let o = Checked::of(&content, "exe6", &tengu).overview(&content, &tengu).unwrap();
            assert_eq!(o.charge_shot, Some(named("charge_shot.tenguman")));
            assert_eq!(o.back_special, Some(named("back_special.tenguman")));
            assert!(content.strings.text(ABILITIES_TABLE, "charge_shot.tenguman").is_some());
            assert!(content.strings.text(ABILITIES_TABLE, "back_special.tenguman").is_some());
        }
    }

    /// EXE5/EXE6 overview reports the exact compiled `buster_charged` count for NaviCust buster bugs,
    /// patch card buster blank bugs, and overrides (`S-395`).
    #[test]
    fn overview_reports_buster_charged_for_exe5_and_exe6() {
        // EXE6: NaviCust buster bug Lv 1/2/3 -> charged 1/2/3; patch card overrides (KnigtMan 1, ScarCrow 2, TopMan 2, AirMan 0).
        {
            let content = exe6_content();
            let builds = Builds::of(&content, "exe6").unwrap();
            let mut clean = builds.new_build(&content, "gregar").unwrap();
            set_navicust(&content, &mut clean, &[], 2);
            let prog = |id: &str| ids::entry(&content, "exe6", "navicust_programs", id).unwrap();
            let atk = prog("attack-1");
            let color = 0u8;
            // Placing 1, 2, 3 plus parts on the command line triggers buster bug Lv 1, 2, 3.
            for (count, expected_level, expected_charged) in [(1usize, 1u8, 1u8), (2, 2, 2), (3, 3, 3)] {
                let mut side = clean.clone();
                let placed: Vec<PlacedProgram> = (0..count)
                    .map(|i| PlacedProgram { program: atk, color, x: (i * 2 + 1) as u8, y: 3, rotation: 0, compressed: false })
                    .collect();
                set_navicust(&content, &mut side, &placed, 2);
                let o = Checked::of(&content, "exe6", &side).overview(&content, &side).unwrap();
                assert!(o.bugs.contains(&level("buster_blanks", expected_level)), "lv{expected_level}: {:?}", o.bugs);
                assert_eq!(o.buster_charged, expected_charged, "lv{expected_level}");
            }
            for (cards, expected_bug, expected_charged) in [
                ("knigtman", Some(amount("buster_blanks", 4, Some(16))), 1u8),
                ("scarcrow", Some(amount("buster_blanks", 4, Some(16))), 2u8),
                ("topman", None, 2u8),
                ("knigtman, airman", None, 0u8),
                ("scarcrow, knigtman", Some(amount("buster_blanks", 4, Some(16))), 1u8),
            ] {
                let mut side = clean.clone();
                side.set_fact(&content, "patch_cards", &patch_cards(&content, "exe6", cards)).unwrap();
                let o = Checked::of(&content, "exe6", &side).overview(&content, &side).unwrap();
                let has_blanks = o.bugs.iter().find(|b| matches!(b, Bug::Named { key, .. } if key == "buster_blanks")).cloned();
                assert_eq!(has_blanks, expected_bug, "exe6 {cards}");
                assert_eq!(o.buster_charged, expected_charged, "exe6 {cards}");
            }
        }
        // EXE5: NaviCust buster bug -> charged 2; Zomon (4,2 -> Lv1, charged 2), Appley (1,2 -> 1/16, charged 2), JunkMan (4,4 -> 4/16, charged 4), VolGear (0,0 -> cleared).
        {
            let content = exe5_content();
            let builds = Builds::of(&content, "exe5").unwrap();
            let mut clean = builds.new_build(&content, "protoman").unwrap();
            set_navicust(&content, &mut clean, &[], 2);
            for (cards, expected_bug, expected_charged) in [
                ("zomon", Some(level("buster_blanks", 1)), 2u8),
                ("appley", Some(amount("buster_blanks", 1, Some(16))), 2u8),
                ("junkman", Some(amount("buster_blanks", 4, Some(16))), 4u8),
                ("junkman, volgear", None, 0u8),
            ] {
                let mut side = clean.clone();
                side.set_fact(&content, "patch_cards", &patch_cards(&content, "exe5", cards)).unwrap();
                let o = Checked::of(&content, "exe5", &side).overview(&content, &side).unwrap();
                let has_blanks = o.bugs.iter().find(|b| matches!(b, Bug::Named { key, .. } if key == "buster_blanks")).cloned();
                assert_eq!(has_blanks, expected_bug, "exe5 {cards}");
                assert_eq!(o.buster_charged, expected_charged, "exe5 {cards}");
            }
        }
    }

    /// Chips whose ROM record omits both `HAS_DAMAGE` and `DAMAGE_SHOWN_VARIABLE`
    /// must display no attack power (`ChipAttack::None`), even when their raw ROM
    /// `damage` field is non-zero (e.g. EXE4/4.5 `FstGauge`, `SloGauge`, `NrthWind`,
    /// `Recov*`, `Geddon*`, `Blinder`, `HolyPanl`, `PnlRetrn` carrying placeholder 40).
    #[test]
    fn chip_attack_hides_non_damaging_chips_with_nonzero_rom_damage() {
        // EXE4.5: FstGauge/SloGauge/NrthWind and other non-damaging chips hide raw ROM damage,
        // while real damaging / SP / variable chips keep their expected attack display.
        {
            let content = crate::testing::exe45_content();
            let side = Side::fresh(&content, "exe45").unwrap();
            let checked = Checked::of(&content, "exe45", &side);
            let given = checked.given();
            let chip = |key: &str| ids::chip(&content, "exe45", key).unwrap();

            for key in [
                "fstgauge", "slogauge", "nrthwind", "blinder", "holypanl", "snctuary",
                "geddon1", "geddon2", "geddon3", "pnlretrn", "recov10", "recov300",
                "popup", "hole", "fullcust", "bugfix", "antinavi", "antirecv",
                "areagrab", "panlgrab", "atk-10", "navi-20", "rockcube", "vdoll",
                "marking", "cannonmode", "ballmode", "swordmode",
            ] {
                assert_eq!(chip_attack(&content, given, chip(key)), ChipAttack::None, "exe45 {key}");
            }
            assert_eq!(chip_attack(&content, given, chip("cannon")), ChipAttack::Fixed(40));
            assert_eq!(chip_attack(&content, given, chip("redsun")), ChipAttack::Fixed(300));
            assert_eq!(chip_attack(&content, given, chip("bluemoon")), ChipAttack::Fixed(400));
            assert_eq!(chip_attack(&content, given, chip("protom-sp")), ChipAttack::Fixed(240));
            for key in ["protom-ds", "muramasa", "custswrd", "numbrbl1"] {
                assert_eq!(chip_attack(&content, given, chip(key)), ChipAttack::Variable, "exe45 {key}");
            }
        }

        // EXE4: same placeholder-40 support chips must not display attack power.
        {
            let content = exe4_content();
            let chip = |key: &str| ids::chip(&content, "exe4", key).unwrap();
            for key in ["fstgauge", "slogauge", "nrthwind", "blinder", "holypanl", "geddon3", "pnlretrn", "recov10", "areagrab", "atk-10", "rockcube"] {
                assert_eq!(chip_attack(&content, None, chip(key)), ChipAttack::None, "exe4 {key}");
            }
            assert_eq!(chip_attack(&content, None, chip("cannon")), ChipAttack::Fixed(40));
        }

        // EXE6: ComingRd/GoingRd (raw damage 40), modifiers, grabs, obstacles, and flagless PAs hide attack.
        {
            let content = exe6_content();
            let chip = |key: &str| ids::chip(&content, "exe6", key).unwrap();
            for key in ["comingrd", "goingrd", "areagrab", "atk-10", "navi-20", "rockcube", "anubis", "dblhero", "crosover"] {
                assert_eq!(chip_attack(&content, None, chip(key)), ChipAttack::None, "exe6 {key}");
            }
            assert_eq!(chip_attack(&content, None, chip("cannon")), ChipAttack::Fixed(40));
        }

        // EXE2 & EXE3: support/modifier chips with non-zero internal damage hide attack.
        {
            let exe2 = crate::testing::exe2_content();
            for key in ["repair", "snctuary", "areagrab", "atk-10", "rockcube", "wind", "fan"] {
                let id = ids::chip(&exe2, "exe2", key).unwrap();
                assert_eq!(chip_attack(&exe2, None, id), ChipAttack::None, "exe2 {key}");
            }
            let exe3 = crate::testing::exe3_content();
            for key in ["areagrab", "atk-10", "navi-20", "rockcube", "guard"] {
                let id = ids::chip(&exe3, "exe3", key).unwrap();
                assert_eq!(chip_attack(&exe3, None, id), ChipAttack::None, "exe3 {key}");
            }
            for key in ["mettaur", "bunny", "swordy"] {
                let id = ids::chip(&exe3, "exe3", key).unwrap();
                assert_eq!(chip_attack(&exe3, None, id), ChipAttack::Variable, "exe3 {key}");
            }
        }
    }
}

