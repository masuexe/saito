//! The Patch cards tab of a build's editor (docs/design/app-ui.md §6, "Patch cards"; §2 items 19 and 20).
//!
//! A card's number, name, MB, slot and lines are the game's data (`crate::builds::cards`: its effects' lines from
//! the strings, a bug's marked; its number its own, the game's compat tables' (`Kit::card_number`); its
//! MB the field the rules' budget names). What the cards may be is the game's rules': the list's budget and why a card can't go in now
//! (saito-match's `Overview::budget`, `Budget::refusal`), and in a game whose cards go in slots, each card's own
//! (`Builds::slots`: `Slots::own`, `held`, `put`, `clear`). What they add up to is the build's overview without its
//! NaviCust.
//!
//! **Enter on one of the build's cards goes to the library** (on a phone, its sheet); **Enter on a card of the
//! library puts it in**: at the end of the list, or in the slot it belongs in, in place of the card there, and the
//! cursor stays in the library; Enter (or Del, or a click) on a card of the library that is in takes it out again,
//! so a card is put in and taken out from where the cursor is. Del takes the build's card under the cursor out;
//! `[` and `]` (the pad's north button: up) move it in the list's order, which matters (a later card can undo an
//! earlier one's work). **CLEAR** at the right end of the cards' header (or **X**; docs/design/app-ui.md §2.71) takes
//! every card out (in a game with slots, empties every slot), as one change, asked first (`editor::ask_clear`). A card,
//! or a card's variant, the build's ruleset holds back isn't put in nor chosen (docs/design/app-ui.md
//! §2.68): its library row is greyed and says "Not allowed" in the error red, and putting it in is refused as the
//! budget's refusals are; one a build holds all the same can be taken out.
//!
//! **The mouse:** a click on one of the build's cards marks it (the focus stays on it); a right click takes it out, as
//! Del does (a right click on a library card that is in, too). A card dragged to another place in the list moves
//! there, those between shifting toward where it was (the keys' edit, `ListEdit::Move`); dragged onto the library, it
//! is taken out. A library's card dragged onto the list goes in at that place, those from there on shifting on
//! (`ListEdit::Insert`; one that is in already moves there), refused as a click's is. In a game whose cards go in
//! slots each card's slot is its own: a slot's card dragged goes back to its slot anywhere but onto the library, which
//! empties the slot, and a library's card let go anywhere over the slots goes in its own, as a click puts it.
//!
//! **The strip** describes the card under the cursor, the build's or the library's: its number, name, MB or slot,
//! and its lines in its card screen's two groups. A row shows the card's number, name and MB alone (the user: "the
//! name isn't very visible on the patch cards view"); while the pointer is on a row, the strip describes that one, and
//! the focused one again once it has left (docs/design/app-ui.md §2.64).
//!
//! **A card with variants** (one each version's ROM gives effects of its own: Bass-Cross MegaMan, docs/design/versions.md
//! §2.1) is in the library once for each, as a NaviCust program is once for each of its colors: its name with the
//! variant's (the group's), its lines that variant's. Putting one in chooses it for the card; the card is in the
//! build once, so putting the other in while one is chooses the other in its place.

use crate::builds::cards::{self, Card, Line};
use crate::builds::edit::{self, ListEdit};
use crate::builds::grid;
use crate::builds::search::{MAX_QUERY_LEN, Query, Tier};
use crate::input::{Action, KeyPress};
use crate::screens::builds::editor::{self, Draft, Tab};
use crate::shell::Shell;
use crate::sound::Cue;
use saito_battle::Content;
use saito_content_api::{EntryHandle, FieldType, Registry};
use saito_match::Wrong;
use saito_match::build::{Budget, Checked, EntryRefusal};
use saito_match::facts::Stated;
use saito_ui::{BuildWords, CardCounts, CardDetail, CardFilterOption, CardLine, CardRow, EditorTab, PatchCardsView};
use i_slint_backend_winit::winit::keyboard::KeyCode;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::collections::HashSet;

/// The setup field of the cards installed.
pub const FIELD: &str = "patch_cards";

/// The most letters a search has.
const SEARCH_LENGTH: usize = MAX_QUERY_LEN;

/// The lines each of the strip's groups has room for.
const GROUP_LINES: usize = 4;

/// The sorts, in the order the library's select lists them (`PatchCardsView.sorts`): the number, the name, the MB
/// (in a game with slots, the slot).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Number,
    Name,
    Cost,
}
const SORTS: [Sort; 3] = [Sort::Number, Sort::Name, Sort::Cost];

/// Choose `variant` for card `h` in the side's list (none: it has none to choose): whether it took.
fn with_variant(content: &Content, side: &mut saito_match::Side, h: EntryHandle, variant: Option<&str>) -> bool {
    let Some(v) = variant else { return true };
    let Some(Stated::List(items)) = side.facts.get(content, FIELD) else { return false };
    let Some(i) = items.iter().position(|x| x.defs().first() == Some(&h.0)) else { return false };
    edit::variant(content, side, FIELD, i, Some(v))
}

/// Card `card` as a ruleset holds it back.
fn item((h, variant): &Card) -> saito_match::ruleset::Item {
    saito_match::ruleset::Item { def: h.0, variant: variant.clone() }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Described {
    Installed(usize),
    Row(usize),
}

#[derive(Default)]
pub struct PatchCards {
    /// The collection the cards are of, and its cards in the library's order.
    collection: String,
    cards: Vec<EntryHandle>,
    /// The library's rows, as sorted and searched: each card, in each of its variants.
    rows: Vec<Card>,
    /// The build's row the cursor was last on (in a game with slots, the slot).
    slot: usize,
    in_library: bool,
    row: usize,
    search: String,
    sort: usize,
    descending: bool,
    described: Option<Described>,
    /// The row the pointer is on, which the strip describes in its place (`editor::hover`).
    hovered: Option<Described>,
    landed: i32,
    refused: i32,
    /// Why the last card wasn't put in, until the cursor moves.
    notice: Option<String>,
    /// The bugs the panel said last: one that wasn't there pulses.
    bugs: Option<Vec<String>>,
    /// Global toggle switch to show/hide per-card two-column details (`S-153`).
    show_details: bool,
    /// Individually expanded installed card indices (`S-153`).
    expanded_installed: HashSet<usize>,
    /// Currently expanded library/catalog row index (`S-153`).
    library_expanded: Option<usize>,
    /// Global toggle switch to expand two-column details for all cards in the library (`S-172`).
    lib_show_details: bool,
    /// Whether the library trait filter panel is open (`S-172`).
    filter_open: bool,
    /// Filter tags present on at least one patch card in the current game (`S-172`).
    available_filters: Vec<cards::FilterTag>,
    /// Checked filter tags (AND-matched against library cards, `S-172`).
    active_filters: Vec<cards::FilterTag>,
}

/// The collection of the definitions field `name`'s list holds (directly, or a field of its records).
fn collection_of(content: &Content, name: &str) -> Option<String> {
    let field = saito_match::facts::field(content, name)?;
    let element = match field.ty {
        FieldType::List(e, _) | FieldType::Array(e, _) => e,
        t => t,
    };
    match element {
        FieldType::Ref(Registry::Entry, Some(c)) => Some(c.clone()),
        FieldType::Record(fields) => fields.fields().iter().find_map(|f| match &f.ty {
            FieldType::Ref(Registry::Entry, Some(c)) => Some(c.clone()),
            _ => None,
        }),
        _ => None,
    }
}

/// How many entries field `name`'s list holds at most.
fn room_of(content: &Content, name: &str) -> usize {
    match saito_match::facts::field(content, name).map(|f| f.ty) {
        Some(FieldType::List(_, n)) => *n as usize,
        Some(FieldType::Array(_, n)) => *n as usize,
        _ => 0,
    }
}

impl PatchCards {
    /// The cards' collection and the library, read the first time.
    fn read(&mut self, draft: &Draft) {
        if !self.collection.is_empty() {
            return;
        }
        let content = draft.content();
        let Some(collection) = collection_of(content, FIELD) else { return };
        let mut cards: Vec<((), EntryHandle)> = edit::of_game(content, &draft.kit.game, Registry::Entry, Some(&collection)).into_iter().map(|h| ((), EntryHandle(h))).collect();
        draft.kit.order.entries(content, &collection, &mut cards);
        self.cards = cards.into_iter().map(|(_, h)| h).collect();
        let mut present = HashSet::new();
        for &h in &self.cards {
            let variants = saito_match::ruleset::variants_of(content, Registry::Entry, h.0);
            if variants.is_empty() {
                present.extend(cards::filter_tags(content, h, None));
            } else {
                for v in variants {
                    present.extend(cards::filter_tags(content, h, Some(&v)));
                }
            }
        }
        self.available_filters = cards::FilterTag::ALL.iter().copied().filter(|t| present.contains(t)).collect();
        self.collection = collection;
    }

    /// The game's cards go in slots (EXE4's).
    fn slotted(draft: &Draft) -> bool {
        draft.kit.builds.slots.as_ref().is_some_and(|s| s.field == FIELD)
    }

    /// What the build holds: its cards in order, each with its variant, and, while the list has room, an empty row
    /// after them; in a game with slots, what each slot holds.
    fn installed(draft: &Draft) -> Vec<Option<Card>> {
        let content = draft.content();
        let mut out = cards::held(&draft.kit.builds, content, draft.side(), FIELD);
        if !PatchCards::slotted(draft) && out.len() < room_of(content, FIELD) {
            out.push(None);
        }
        out
    }

    /// The card's number as its game shows it (`074`).
    fn number(&self, draft: &Draft, h: EntryHandle) -> String {
        let id = draft.content().defs.entry(h).id();
        draft.kit.card_number(id).map(|n| format!("{n:03}")).unwrap_or_default()
    }

    /// The library's rows, as sorted and searched.
    fn list(&mut self, shell: &Shell, draft: &Draft, budget: Option<&Budget>) {
        let content = draft.content();
        let slots = draft.kit.builds.slots.clone();
        let opts = shell.settings.search_options();
        let query = Query::with_options(&self.search, opts);
        let alias_tags = cards::search_alias_tags(&self.search);
        let alias_queries: Vec<Query> = cards::expand_search_aliases(&self.search)
            .into_iter()
            .map(|q| Query::with_options(&q, crate::builds::search::SearchOptions { match_description: true, ..opts }))
            .collect();
        let slot_filter = slots.as_ref().filter(|s| s.field == FIELD).map(|s| (s, self.slot));
        let rows: Vec<Card> = draft.with_words(shell, |words| {
            let extra = if query.is_empty() { &[] } else { words.kit.extra_locales() };
            let named = cards::named_by(words.kit);
            let mut found: Vec<(Tier, String, u32, Card)> = self
                .cards
                .iter()
                .filter(|&&h| draft.patch_card_allowed(h))
                .filter(|&&h| slot_filter.is_none_or(|(s, slot)| s.own(content, h) == Some(slot)))
                .flat_map(|&h| {
                    let name = words.names.entry(h);
                    let cost = match (&slots, budget) {
                        (Some(s), _) if s.field == FIELD => s.own(content, h).map_or(u32::MAX, |n| n as u32),
                        (_, Some(b)) => b.cost_of(content, h),
                        _ => 0,
                    };
                    // (Each of its variants, in their order; a card without, itself.)
                    let variants = saito_match::ruleset::variants_of(content, Registry::Entry, h.0);
                    let variants: Vec<Option<String>> = if variants.is_empty() { vec![None] } else { variants.into_iter().map(Some).collect() };
                    variants
                        .into_iter()
                        .filter_map(|v| {
                            let card = (h, v);
                            let card_tags = if !self.active_filters.is_empty() || !alias_tags.is_empty() {
                                Some(cards::filter_tags(content, card.0, card.1.as_deref()))
                            } else {
                                None
                            };
                            if !self.active_filters.is_empty() {
                                let tags = card_tags.as_deref().unwrap_or(&[]);
                                if !cards::matches_filters(tags, &self.active_filters) {
                                    return None;
                                }
                            }
                            let tier = if query.is_empty() {
                                Some(Tier::DisplayName)
                            } else {
                                let display = PatchCards::name_of(shell, words, &card);
                                let effects: String = cards::lines(words.names, card.0, card.1.as_deref(), &named)
                                    .unwrap_or_default()
                                    .iter()
                                    .map(|l| cards::display_text(l, &words.kit.game, words.i18n.code))
                                    .collect::<Vec<_>>()
                                    .join(" ");
                                query
                                    .match_entry(words.names, extra, card.0, Some(display.as_str()), (!effects.is_empty()).then_some(effects.as_str()))
                                    .or_else(|| {
                                        if !alias_tags.is_empty() {
                                            let tags = card_tags.as_deref().unwrap_or(&[]);
                                            if alias_tags.iter().any(|t| tags.contains(t)) {
                                                return Some(Tier::Description);
                                            }
                                        }
                                        if !alias_queries.is_empty() && !effects.is_empty() {
                                            for aq in &alias_queries {
                                                if aq.match_item("", &[], Some(effects.as_str()), &[]).is_some() {
                                                    return Some(Tier::Description);
                                                }
                                            }
                                        }
                                        if !query.can_match_other_description() {
                                            return None;
                                        }
                                        let active_lang = words.names.strings.map_or(saito_content::locale::OWN, |s| s.language.as_str());
                                        let base_table = std::iter::once((saito_content::locale::OWN, None));
                                        let extra_tables = extra.iter().map(|s| (s.language.as_str(), Some(s.as_ref())));
                                        base_table
                                            .chain(extra_tables)
                                            .filter(|(lang, _)| *lang != active_lang)
                                            .any(|(lang, strings)| {
                                                let other_names = crate::games::Names { content, strings };
                                                let text: String = cards::lines(&other_names, card.0, card.1.as_deref(), &named)
                                                    .unwrap_or_default()
                                                    .iter()
                                                    .map(|l| cards::display_text(l, &words.kit.game, lang))
                                                    .collect::<Vec<_>>()
                                                    .join(" ");
                                                query.matches_other_description(&text)
                                            })
                                            .then_some(Tier::OtherDescription)
                                    })
                            }?;
                            Some((tier, name.clone(), cost, card))
                        })
                        .collect::<Vec<_>>()
                })
                .collect();
            // (The library's order is the cards' numbers': a sort by name or cost keeps it among equals.)
            match SORTS[self.sort.min(SORTS.len() - 1)] {
                Sort::Number => {}
                Sort::Name => found.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase())),
                Sort::Cost => found.sort_by_key(|f| f.2),
            }
            if self.descending {
                found.reverse();
            }
            if !query.is_empty() {
                found.sort_by_key(|f| f.0);
            }
            found.into_iter().map(|f| f.3).collect()
        });
        self.rows = rows;
    }

    /// A card's name as the strip shows it: with its variant's, the group's name, where it has one (a row shows the
    /// card's own and the version's mark).
    fn name_of(shell: &Shell, words: &crate::builds::words::Words, (h, variant): &Card) -> slint::SharedString {
        let name = words.names.entry(*h);
        match variant {
            Some(v) => shell.ui().global::<BuildWords>().invoke_card_variant(name.into(), words.kit.version_name(words.names, v).into()),
            None => name.into(),
        }
    }

    /// A card's lines split cleanly into `(parameters, abilities_and_bugs)` with EXE3/EXE4 bug behavior notes (`S-153`, `S-154`).
    fn card_columns(words: &crate::builds::words::Words, card: &Card) -> (Vec<CardLine>, Vec<CardLine>) {
        let named = cards::named_by(words.kit);
        let lines = cards::lines(words.names, card.0, card.1.as_deref(), &named).unwrap_or_default();
        let (params, abilities) = cards::split_groups(&lines);
        let to_ui = |ls: Vec<&Line>| -> Vec<CardLine> {
            ls.into_iter()
                .map(|l| CardLine {
                    text: cards::display_text(l, &words.kit.game, words.i18n.code).into(),
                    bug: l.bug,
                })
                .collect()
        };
        (to_ui(params), to_ui(abilities))
    }

    /// The localized `(Parameter, Ability)` column titles for `words`'s game (`S-153`).
    fn group_titles(view: &PatchCardsView, words: &crate::builds::words::Words) -> (String, String) {
        let param = words.names.text(cards::GROUPS, cards::GROUP_PARAMETER).unwrap_or_else(|| view.get_parameter_title().into());
        let abil = words.names.text(cards::GROUPS, cards::GROUP_ABILITY).unwrap_or_else(|| view.get_ability_title().into());
        (param, abil)
    }

    /// Stable lookup key (`<game>:<local-id>`) for localized patch card tip banners (`S-212`).
    fn card_tip_key(content: &saito_battle::Content, game: &str, h: EntryHandle) -> String {
        let local = saito_match::ids::local(content.defs.entry(h).id());
        format!("{game}:{local}")
    }

    /// Localized orange explanatory tip banner for patch card `h` (`S-212`), empty when none applies.
    fn card_tip(view: &PatchCardsView, content: &saito_battle::Content, game: &str, h: EntryHandle) -> slint::SharedString {
        view.invoke_card_tip(PatchCards::card_tip_key(content, game, h).into())
    }

    /// A card as a row shows it (none: an empty row or slot). `with_columns` populates full per-card two-column details.
    fn row_of(&self, shell: &Shell, draft: &Draft, card: Option<&Card>, slot: Option<usize>, budget: Option<&Budget>, with_columns: bool) -> CardRow {
        let content = draft.content();
        let slots = draft.kit.builds.slots.as_ref().filter(|s| s.field == FIELD);
        let slot_name = |n: usize| slots.and_then(|s| s.name(n)).unwrap_or_default().to_string();
        let ui = shell.ui();
        let view = ui.global::<PatchCardsView>();
        let say = ui.global::<BuildWords>();
        let Some(card) = card else { return CardRow { slot: slot.map(slot_name).unwrap_or_default().into(), ..Default::default() } };
        let h = card.0;
        draft.with_words(shell, |words| {
            let own = slots.and_then(|s| s.own(content, h));
            let (parameters, abilities, tip) = if with_columns {
                let (p, a) = PatchCards::card_columns(words, card);
                let tip = PatchCards::card_tip(&view, content, &words.kit.game, h);
                (p, a, tip)
            } else {
                (Vec::new(), Vec::new(), slint::SharedString::default())
            };
            CardRow {
                there: true,
                number: self.number(draft, h).into(),
                // (Its variant's version is its mark, after the card's own name: the strip says both in words.)
                name: words.names.entry(h).into(),
                version: words.kit.version_tag_of(words.names, Registry::Entry, &item(card)),
                megabytes: budget.map(|b| say.invoke_megabytes(b.cost_of(content, h) as i32)).unwrap_or_default(),
                slot: slot.or(own).map(slot_name).unwrap_or_default().into(),
                parameters: ModelRc::new(VecModel::from(parameters)),
                abilities: ModelRc::new(VecModel::from(abilities)),
                tip,
                ..Default::default()
            }
        })
    }

    /// The build's problems with its card at `i` of `installed` (none: an empty slot), the ruleset's among them (a card
    /// or a variant it holds back, a version's variant in a build that mixes versions under one version per build): its
    /// own, by its place in the list's records, from 0; and the cards' MB past the list's, which every card counts in.
    fn problems<'d>(draft: &'d Draft, installed: &[Option<Card>], i: usize) -> Vec<&'d saito_match::check::Problem> {
        let Some(Some(card)) = installed.get(i) else { return Vec::new() };
        let place = installed[..i].iter().flatten().count();
        let own = draft.checked.problems.iter().filter(|p| p.field.as_deref() == Some(FIELD) && (p.at(place) || matches!(p.what, Wrong::Budget(_))));
        own.chain(draft.mixing(Registry::Entry, &item(card))).collect()
    }

    /// The cards' problems about no card of the build's (a fact of them a build made by hand states wrong): every card's
    /// strip says them after its own (docs/design/app-ui.md §2.66).
    fn unplaced<'d>(draft: &'d Draft, installed: &[Option<Card>]) -> Vec<&'d saito_match::check::Problem> {
        let cards = installed.iter().flatten().count();
        let placed = |p: &saito_match::check::Problem| matches!(p.what, Wrong::Budget(_) | Wrong::Mixed { .. }) || p.entry.is_some_and(|e| e < cards);
        draft.pane_problems(&[FIELD.to_string()], false).into_iter().filter(|p| !placed(p)).collect()
    }

    /// The build's cards (or slots), each marked where the build's problems are about it, their counts (the MB past the
    /// list's in the error red) and in a phone's header what the game's rules have against them (one, or all), and what
    /// they add up to (docs/design/app-ui.md §2.66).
    fn show_installed(&mut self, shell: &Shell, draft: &mut Draft, budget: Option<&Budget>) {
        let installed = PatchCards::installed(draft);
        let slotted = PatchCards::slotted(draft);
        self.expanded_installed.retain(|&i| installed.get(i).is_some_and(Option::is_some));
        let rows: Vec<CardRow> = installed
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let mut row = self.row_of(shell, draft, c.as_ref(), slotted.then_some(i), budget, true);
                row.bad |= !PatchCards::problems(draft, &installed, i).is_empty();
                row.expanded = c.is_some() && self.expanded_installed.contains(&i);
                row
            })
            .collect();
        let ui = shell.ui();
        let view = ui.global::<PatchCardsView>();
        let cards = installed.iter().flatten().count() as i32;
        view.set_installed(ModelRc::new(VecModel::from(rows)));
        view.set_show_details(self.show_details);
        view.set_slot(self.slot.min(installed.len().saturating_sub(1)) as i32);
        view.set_counts(CardCounts {
            cards,
            megabytes: budget.map_or(0, |b| b.count.used as i32),
            limit: budget.map_or(0, |b| b.count.limit as i32),
            budget: budget.is_some(),
            slotted,
            filled: cards,
            slots: if slotted { installed.len() as i32 } else { 0 },
        });
        view.set_problems(draft.pane_line(shell, &[FIELD.to_string()], false).into());
        // What the cards add up to: the build without its NaviCust, overviewed, in the EFFECTS and BUGS panels as
        // the NaviCust's are.
        let content = draft.content().clone();
        let mut bare = draft.side().clone();
        let _ = bare.set_fact(&content, grid::PIECES_FIELD, &[]);
        let alone = Checked::of(&content, &draft.kit.game, &bare).overview(&content, &bare);
        let panels = super::navicust::effect_panels(shell, draft, alone.as_ref(), &mut self.bugs);
        view.set_effects(ModelRc::new(VecModel::from(panels.effects)));
        view.set_bugs(ModelRc::new(VecModel::from(panels.bugs)));
        view.set_effect_items(panels.effect_items);
        view.set_bug_items(panels.bug_items);
    }

    /// The library's pane: each card with whether it is in, or why it can't go in.
    fn show_library(&self, shell: &Shell, draft: &Draft, budget: Option<&Budget>) {
        let content = draft.content();
        let slots = draft.kit.builds.slots.as_ref().filter(|s| s.field == FIELD);
        let held: Vec<Option<Card>> = PatchCards::installed(draft);
        let rows: Vec<CardRow> = self
            .rows
            .iter()
            .map(|card| {
                let h = card.0;
                let mut row = self.row_of(shell, draft, Some(card), None, budget, self.lib_show_details);
                let is_in = held.contains(&Some(card.clone()));
                // (Its card in, of another variant: putting this one in chooses it, nothing refuses it.)
                let other = !is_in && held.iter().flatten().any(|c| c.0 == h);
                // (A card that is in says so, and isn't greyed: Enter takes it out again. In a game with slots a
                // card goes in its own slot whatever it holds: no card is refused.)
                let refusal = if is_in || slots.is_some() || other { None } else { budget.and_then(|b| b.refusal(content, draft.side(), h)) };
                if !draft.allows_item(FIELD, &item(card)) {
                    // (One the build's ruleset doesn't allow says so in the error red, greyed where it isn't
                    // in: it can't be put in, docs/design/app-ui.md §2.68. One that is in all the same can be taken out.)
                    row.note = shell.ui().global::<BuildWords>().invoke_not_allowed_here();
                    row.refused = !is_in;
                    row.bad = true;
                } else if is_in {
                    // (Its note says no reason: the build's card a problem is about is marked in the build's list, its
                    // name in the error red, docs/design/app-ui.md §2.66.)
                    row.note = shell.ui().global::<BuildWords>().invoke_installed();
                } else if let Some(refusal) = refusal {
                    row.note = draft.with_words(shell, |w| w.entry_refusal(refusal)).into();
                    row.refused = true;
                    row.bad = matches!(refusal, EntryRefusal::Needs { .. });
                }
                row
            })
            .collect();
        let ui = shell.ui();
        let view = ui.global::<PatchCardsView>();
        view.set_rows(ModelRc::new(VecModel::from(rows)));
        view.set_search(self.search.as_str().into());
        view.set_sort(self.sort as i32);
        view.set_descending(self.descending);
        view.set_in_library(self.in_library);
        view.set_on_installed(self.on_installed(shell, draft).is_some());
        view.set_lib_show_details(self.lib_show_details);
        view.set_filter_open(self.filter_open);
        view.set_filter_active_count(self.active_filters.len() as i32);
        let mut filter_params = Vec::new();
        let mut filter_abilities = Vec::new();
        for (idx, &tag) in self.available_filters.iter().enumerate() {
            let opt = CardFilterOption {
                label: view.invoke_filter_label(tag.key().into()),
                active: self.active_filters.contains(&tag),
                index: idx as i32,
            };
            if tag.is_parameter() {
                filter_params.push(opt);
            } else {
                filter_abilities.push(opt);
            }
        }
        view.set_filter_params(ModelRc::new(VecModel::from(filter_params)));
        view.set_filter_abilities(ModelRc::new(VecModel::from(filter_abilities)));
    }

    /// The library's row under the cursor, if its card is in: its place among the build's (Confirm and Del take it
    /// out again).
    fn on_installed(&self, shell: &Shell, draft: &Draft) -> Option<(usize, usize)> {
        let row = shell.nav.focused().filter(|k| k.id == "lib.rows").map(|k| k.index.max(0) as usize)?;
        let card = self.rows.get(row)?.clone();
        PatchCards::installed(draft).iter().position(|c| *c == Some(card.clone())).map(|i| (row, i))
    }

    /// The strip: the card under the cursor, the build's or the library's; while the pointer is on a row, that one.
    fn show_detail(&self, shell: &Shell, draft: &Draft, budget: Option<&Budget>) {
        let content = draft.content();
        let installed = PatchCards::installed(draft);
        let slots = draft.kit.builds.slots.as_ref().filter(|s| s.field == FIELD);
        let ui = shell.ui();
        let view = ui.global::<PatchCardsView>();
        let say = ui.global::<BuildWords>();
        let hovered = self.hovered.filter(|h| match *h {
            Described::Installed(i) => i < installed.len(),
            Described::Row(r) => r < self.rows.len(),
        });
        // (Why the focused card wasn't put in is the focused card's.)
        let notice = if hovered.is_some_and(|h| Some(h) != self.described) { None } else { self.notice.clone() };
        let (card, at) = match hovered.or(self.described) {
            Some(Described::Installed(i)) => (installed.get(i).cloned().flatten(), Some(i)),
            Some(Described::Row(r)) => (self.rows.get(r).cloned(), None),
            None => (None, None),
        };
        // (What the build's problems have against its card described, the ruleset's among them, then what is against the
        // cards and about none of them: said where nothing was refused, docs/design/app-ui.md §2.66.)
        let fault = at
            .filter(|&i| installed.get(i).is_some_and(Option::is_some))
            .map(|i| draft.line(shell, PatchCards::problems(draft, &installed, i).into_iter().chain(PatchCards::unplaced(draft, &installed))))
            .unwrap_or_default();
        let detail = draft.with_words(shell, |words| {
            // Why a library's card can't go in, the strip's refusal, said before what is against it.
            let problem = match (&card, at) {
                (Some(c), None) if !draft.allows_item(FIELD, &item(c)) && !installed.contains(&Some(c.clone())) => Some(say.invoke_not_allowed_here().to_string()),
                (Some((h, _)), None) if slots.is_none() => budget.and_then(|b| b.refusal(content, draft.side(), *h)).filter(|r| matches!(r, EntryRefusal::Needs { .. })).map(|r| words.entry_refusal(r)),
                _ => None,
            };
            let problem = notice.or(problem).unwrap_or_default();
            let Some(card) = card else { return CardDetail { problem: problem.into(), fault: fault.into(), ..Default::default() } };
            let h = card.0;
            let (params, abilities) = PatchCards::card_columns(words, &card);
            let titles = PatchCards::group_titles(&view, words);
            let fit = |ls: Vec<CardLine>| -> Vec<CardLine> {
                let len = ls.len();
                let mut out: Vec<CardLine> = ls.into_iter().take(if len > GROUP_LINES { GROUP_LINES - 1 } else { GROUP_LINES }).collect();
                if len > GROUP_LINES {
                    out.push(CardLine { text: say.invoke_more((len - (GROUP_LINES - 1)) as i32), bug: false });
                }
                out
            };
            let own = slots.and_then(|s| s.own(content, h)).and_then(|n| slots?.name(n));
            let facts: Vec<String> = [budget.map(|b| say.invoke_megabytes(b.cost_of(content, h) as i32).to_string()), own.map(|n| view.invoke_slot_word(n.into()).to_string())].into_iter().flatten().collect();
            CardDetail {
                there: true,
                number: self.number(draft, h).into(),
                name: PatchCards::name_of(shell, words, &card),
                facts: facts.join(" · ").into(),
                problem: problem.into(),
                fault: fault.into(),
                first_title: titles.0.into(),
                first: ModelRc::new(VecModel::from(fit(params))),
                second_title: titles.1.into(),
                second: ModelRc::new(VecModel::from(fit(abilities))),
                tip: PatchCards::card_tip(&view, content, &words.kit.game, h),
            }
        });
        view.set_detail(detail);
        self.show_library_detail(shell, draft, budget);
    }

    /// The expandable per-card detail drawer inside the library/catalog pane (`S-153`).
    fn show_library_detail(&self, shell: &Shell, draft: &Draft, budget: Option<&Budget>) {
        let ui = shell.ui();
        let view = ui.global::<PatchCardsView>();
        let expanded = self.library_expanded.filter(|&r| r < self.rows.len());
        view.set_library_expanded(expanded.map_or(-1, |r| r as i32));
        let Some(row) = expanded else {
            view.set_library_detail(CardDetail::default());
            return;
        };
        let card = &self.rows[row];
        let h = card.0;
        let content = draft.content();
        let slots = draft.kit.builds.slots.as_ref().filter(|s| s.field == FIELD);
        let say = ui.global::<BuildWords>();
        let detail = draft.with_words(shell, |words| {
            let (params, abilities) = PatchCards::card_columns(words, card);
            let titles = PatchCards::group_titles(&view, words);
            let own = slots.and_then(|s| s.own(content, h)).and_then(|n| slots?.name(n));
            let facts: Vec<String> = [budget.map(|b| say.invoke_megabytes(b.cost_of(content, h) as i32).to_string()), own.map(|n| view.invoke_slot_word(n.into()).to_string())].into_iter().flatten().collect();
            CardDetail {
                there: true,
                number: self.number(draft, h).into(),
                name: PatchCards::name_of(shell, words, card),
                facts: facts.join(" · ").into(),
                first_title: titles.0.into(),
                first: ModelRc::new(VecModel::from(params)),
                second_title: titles.1.into(),
                second: ModelRc::new(VecModel::from(abilities)),
                tip: PatchCards::card_tip(&view, content, &words.kit.game, h),
                ..Default::default()
            }
        });
        view.set_library_detail(detail);
    }

    /// The list's budget, as the build stands.
    fn budget(draft: &mut Draft) -> Option<Budget> {
        let content = draft.content().clone();
        let side = draft.side().clone();
        draft.checked.overview(&content, &side).and_then(|o| o.budget(FIELD).cloned())
    }

    /// The build's cards changed (or the library's order, or the search): everything shown anew.
    fn changed(&mut self, shell: &Shell, draft: &mut Draft) {
        let budget = PatchCards::budget(draft);
        self.list(shell, draft, budget.as_ref());
        self.show_installed(shell, draft, budget.as_ref());
        self.show_library(shell, draft, budget.as_ref());
        self.show_detail(shell, draft, budget.as_ref());
    }

    /// Put row `row`'s card in: at the end of the list, or in its own slot in place of what that slot held; one
    /// already in is taken out again (it flies back to its row), and one in of another variant is this one now. A
    /// card the list can't take isn't put in: its row shakes, and the strip says why.
    fn put(&mut self, shell: &mut Shell, draft: &mut Draft, row: usize) {
        let Some(card) = self.rows.get(row).cloned() else { return };
        let h = card.0;
        let installed = PatchCards::installed(draft);
        if let Some(i) = installed.iter().position(|c| *c == Some(card.clone())) {
            let name = draft.with_words(shell, |w| w.names.entry(h));
            shell.fly(("card", i as i32), ("lib.rows", row as i32), slint::Image::default(), &name);
            return self.remove(shell, draft, i);
        }
        if let Some(i) = installed.iter().position(|c| c.as_ref().is_some_and(|c| c.0 == h)) {
            // (A variant the ruleset doesn't allow isn't chosen either.)
            if !draft.allows_item(FIELD, &item(&card)) {
                self.refuse(shell, draft, row, &card);
                return;
            }
            if draft.edit(|content, side| edit::variant(content, side, FIELD, i, card.1.as_deref())) {
                self.land(shell, draft, row, h, i);
            }
            return;
        }
        if self.refuse(shell, draft, row, &card) {
            return;
        }
        let slots = draft.kit.builds.slots.clone().filter(|s| s.field == FIELD);
        let mut into = None;
        let changed = draft.edit(|content, side| match &slots {
            Some(s) => match s.put(content, side, h) {
                Ok(slot) => {
                    into = Some(slot);
                    true
                }
                Err(why) => {
                    crate::errors::log("putting a patch card in its slot", &why);
                    false
                }
            },
            None => edit::list(content, side, FIELD, ListEdit::Add(h.0)) && with_variant(content, side, h, card.1.as_deref()),
        });
        if !changed {
            return shell.sound.play(Cue::Refused);
        }
        let landed = into.unwrap_or_else(|| PatchCards::installed(draft).iter().position(|c| c.as_ref().is_some_and(|c| c.0 == h)).unwrap_or(0));
        self.land(shell, draft, row, h, landed);
    }

    /// Whether the list can't take row `row`'s card `h` (the build's ruleset doesn't allow it, its MB, or no
    /// room): if so its row shakes, and the strip says why. (In a game with slots a card goes in its own slot, whatever
    /// it holds: only the ruleset refuses one.)
    fn refuse(&mut self, shell: &mut Shell, draft: &mut Draft, row: usize, card: &Card) -> bool {
        let h = card.0;
        let budget = PatchCards::budget(draft);
        let refusal = (!PatchCards::slotted(draft)).then(|| budget.as_ref().and_then(|b| b.refusal(draft.content(), draft.side(), h))).flatten();
        let room = PatchCards::slotted(draft) || PatchCards::installed(draft).iter().flatten().count() < room_of(draft.content(), FIELD);
        let allowed = draft.allows_item(FIELD, &item(card));
        if refusal.is_none() && room && allowed {
            return false;
        }
        let ui = shell.ui();
        let view = ui.global::<PatchCardsView>();
        self.refused += 1;
        view.set_refused(row as i32);
        view.set_refused_seq(self.refused);
        shell.sound.play(Cue::Refused);
        self.notice = match allowed {
            false => Some(shell.ui().global::<BuildWords>().invoke_not_allowed_here().to_string()),
            true => refusal.map(|r| draft.with_words(shell, |w| w.entry_refusal(r))),
        };
        self.show_detail(shell, draft, budget.as_ref());
        true
    }

    /// Row `row`'s card `h` went in at the build's row `landed`: it flies there from its row, and that row flashes and
    /// is the one marked.
    fn land(&mut self, shell: &mut Shell, draft: &mut Draft, row: usize, h: EntryHandle, landed: usize) {
        self.row = row;
        let name = draft.with_words(shell, |w| w.names.entry(h));
        shell.fly(("lib.rows", row as i32), ("card", landed as i32), slint::Image::default(), &name);
        self.landed += 1;
        let ui = shell.ui();
        let view = ui.global::<PatchCardsView>();
        view.set_landed(landed as i32);
        view.set_landed_seq(self.landed);
        shell.sound.play(Cue::Pick);
        self.slot = landed;
        self.notice = None;
        self.changed(shell, draft);
    }

    /// Row `row`'s card dragged onto the build's: in at place `at` of the list, those from there on shifting on (one
    /// that is in already moves there), refused as a click's is; in a game with slots, in its own slot, as a click puts
    /// it (one that is in already stays).
    fn insert(&mut self, shell: &mut Shell, draft: &mut Draft, row: usize, at: usize) {
        let Some(card) = self.rows.get(row).cloned() else { return };
        let h = card.0;
        let installed = PatchCards::installed(draft);
        let held = installed.iter().position(|c| c.as_ref().is_some_and(|c| c.0 == h));
        if PatchCards::slotted(draft) {
            if held.is_none() {
                self.put(shell, draft, row);
            }
            return;
        }
        let at = at.min(installed.iter().flatten().count());
        if let Some(i) = held {
            // (Of another variant: this one is chosen first.)
            if installed[i].as_ref() != Some(&card) {
                if !draft.allows_item(FIELD, &item(&card)) {
                    self.refuse(shell, draft, row, &card);
                    return;
                }
                draft.edit(|content, side| edit::variant(content, side, FIELD, i, card.1.as_deref()));
            }
            let to = if at > i { at - 1 } else { at };
            if to == i || self.move_card(shell, draft, i, to) {
                self.land(shell, draft, row, h, to);
            }
            return;
        }
        if self.refuse(shell, draft, row, &card) {
            return;
        }
        if !draft.edit(|content, side| edit::list(content, side, FIELD, ListEdit::Insert(at, h.0)) && with_variant(content, side, h, card.1.as_deref())) {
            return shell.sound.play(Cue::Refused);
        }
        self.land(shell, draft, row, h, at);
    }

    /// Take the build's card in row `i` out (in a game with slots, empty the slot).
    fn remove(&mut self, shell: &mut Shell, draft: &mut Draft, i: usize) {
        let installed = PatchCards::installed(draft);
        if installed.get(i).cloned().flatten().is_none() {
            return shell.sound.play(Cue::Refused);
        }
        let slots = draft.kit.builds.slots.clone().filter(|s| s.field == FIELD);
        let changed = draft.edit(|content, side| match &slots {
            Some(s) => s.clear(content, side, i).is_ok(),
            None => edit::list(content, side, FIELD, ListEdit::Remove(i)),
        });
        if changed {
            shell.sound.play(Cue::Back);
            self.changed(shell, draft);
        }
    }

    /// CLEAR, answered: every card taken out (in a game with slots, every slot emptied), as one change. The cursor goes
    /// to the build's first row.
    fn clear(&mut self, shell: &mut Shell, draft: &mut Draft) {
        self.notice = None;
        if draft.edit(|content, side| edit::list(content, side, FIELD, ListEdit::Clear)) {
            shell.sound.play(Cue::Back);
        }
        self.slot = 0;
        self.changed(shell, draft);
        shell.nav.focus("card", 0);
    }

    /// Move the build's card in row `i` up or down the list.
    fn shift(&mut self, shell: &mut Shell, draft: &mut Draft, i: usize, up: bool) {
        let Some(to) = (if up { i.checked_sub(1) } else { Some(i + 1) }) else { return shell.sound.play(Cue::Refused) };
        if self.move_card(shell, draft, i, to) {
            shell.sound.play(Cue::Cursor);
        }
    }

    /// Move the build's card in row `i` to row `to`, those between shifting toward where it was: whether it moved
    /// (if not, the refusal's sound is played).
    fn move_card(&mut self, shell: &mut Shell, draft: &mut Draft, i: usize, to: usize) -> bool {
        let cards = PatchCards::installed(draft).iter().flatten().count();
        if PatchCards::slotted(draft) || i >= cards || to >= cards || !draft.edit(|content, side| edit::list(content, side, FIELD, ListEdit::Move(i, to))) {
            shell.sound.play(Cue::Refused);
            return false;
        }
        self.slot = to;
        self.described = Some(Described::Installed(to));
        self.notice = None;
        self.changed(shell, draft);
        if !shell.ui().global::<PatchCardsView>().get_sheet() {
            shell.nav.focus("card", to as i32);
        }
        true
    }

    /// Where card `from` dragged to `at` (the window's point) would land: the card under the pointer (past the last,
    /// the last); none off the list. In a game with slots, its own slot (it can be in no other) while over the list.
    fn drop_at(shell: &Shell, draft: &Draft, from: usize, at: i32) -> Option<usize> {
        let slotted = PatchCards::slotted(draft);
        let rows = if slotted { PatchCards::installed(draft).len() } else { PatchCards::installed(draft).iter().flatten().count() };
        editor::nearest(shell, "card", 0..rows, editor::pointer_at(at), Some("card")).map(|to| if slotted { from } else { to })
    }

    /// Where library row `row`'s card dragged to `at` would go in: the place under the pointer (the empty row after
    /// the cards, at their end), and whether it takes the place of what is there (a game with slots: over the list
    /// anywhere, its own slot), else those from there on shift on; none off the list.
    fn landing(&self, shell: &Shell, draft: &Draft, row: usize, at: i32) -> Option<(usize, bool)> {
        let installed = PatchCards::installed(draft);
        let to = editor::nearest(shell, "card", 0..installed.len(), editor::pointer_at(at), Some("card"))?;
        let slots = draft.kit.builds.slots.as_ref().filter(|s| s.field == FIELD);
        match slots {
            Some(s) => s.own(draft.content(), self.rows.get(row)?.0).map(|own| (own, true)),
            None => Some((to.min(installed.iter().flatten().count()), false)),
        }
    }

    /// The cursor is on the build's row `i`.
    fn on_card(&mut self, shell: &mut Shell, draft: &mut Draft, i: usize) {
        let prev = self.slot;
        self.slot = i;
        self.in_library = false;
        self.described = Some(Described::Installed(i));
        self.notice = None;
        let ui = shell.ui();
        let view = ui.global::<PatchCardsView>();
        view.set_slot(i as i32);
        view.set_in_library(false);
        let budget = PatchCards::budget(draft);
        if PatchCards::slotted(draft) && prev != i {
            self.row = 0;
            self.library_expanded = None;
            self.list(shell, draft, budget.as_ref());
            self.show_library(shell, draft, budget.as_ref());
            shell.nav.list_to_top(&ui, "lib.rows");
        }
        self.show_detail(shell, draft, budget.as_ref());
    }

    /// Back from the library to the build's cards (a phone's sheet shuts).
    fn leave_library(&mut self, shell: &mut Shell) {
        let ui = shell.ui();
        let view = ui.global::<PatchCardsView>();
        if view.get_sheet() {
            view.set_sheet(false);
            shell.nav.close("lib.");
            self.library_expanded = None;
            self.filter_open = false;
            view.set_filter_open(false);
            view.set_library_expanded(-1);
            view.set_library_detail(CardDetail::default());
        }
        self.in_library = false;
        self.described = Some(Described::Installed(self.slot));
        view.set_in_library(false);
        shell.nav.focus("card", self.slot as i32);
    }

    /// The build's row the cursor is on, if it is on one.
    fn focused_card(shell: &Shell) -> Option<usize> {
        shell.nav.focused().filter(|k| k.id == "card").map(|k| k.index.max(0) as usize)
    }
}

impl Tab for PatchCards {
    fn id(&self) -> EditorTab {
        EditorTab::PatchCards
    }

    fn fields(&self, _content: &Content) -> Vec<String> {
        vec![FIELD.into()]
    }

    fn own_navi_only(&self) -> bool {
        true
    }

    fn main(&self) -> &'static str {
        "card"
    }

    fn cursor(&self) -> Option<usize> {
        Some(self.slot)
    }

    fn restore_cursor(&mut self, _draft: &Draft, _other_side: &saito_match::Side, cursor: Option<usize>, _is_undo: bool) {
        if let Some(slot) = cursor {
            self.slot = slot;
            self.described = Some(Described::Installed(slot));
            self.in_library = false;
        }
    }

    fn show(&mut self, shell: &mut Shell, draft: &mut Draft) {
        self.read(draft);
        if self.described.is_none() {
            self.described = Some(Described::Installed(self.slot));
        }
        // (A phone turned sideways has the library beside the cards: its sheet shuts.)
        if !shell.scale.phone && shell.ui().global::<PatchCardsView>().get_sheet() {
            self.leave_library(shell);
        }
        self.changed(shell, draft);
    }

    fn hide(&mut self, shell: &mut Shell, _draft: &mut Draft) {
        self.notice = None;
        self.hovered = None;
        let ui = shell.ui();
        if ui.global::<PatchCardsView>().get_sheet() {
            ui.global::<PatchCardsView>().set_sheet(false);
            shell.nav.close("lib.");
        }
    }

    fn activate(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32) {
        let ui = shell.ui();
        let view = ui.global::<PatchCardsView>();
        match id {
            // One of the build's cards: on to the library (on a phone, its sheet).
            "card" if index >= 0 => {
                self.on_card(shell, draft, index as usize);
                self.in_library = true;
                view.set_in_library(true);
                let row = self.row.min(self.rows.len().saturating_sub(1)) as i32;
                let to = if self.rows.is_empty() { crate::nav::Key::new("lib.search", 0) } else { crate::nav::Key::new("lib.rows", row) };
                if shell.scale.phone {
                    if self.show_details
                        && self.library_expanded.is_none()
                        && let Some(Some(cur)) = PatchCards::installed(draft).get(self.slot).cloned()
                        && let Some(pos) = self.rows.iter().position(|c| *c == cur)
                    {
                        self.library_expanded = Some(pos);
                        let budget = PatchCards::budget(draft);
                        self.show_library_detail(shell, draft, budget.as_ref());
                    }
                    view.set_sheet(true);
                    shell.nav.open("lib.", to);
                } else {
                    shell.nav.focus(&to.id, to.index);
                }
            }
            "lib.rows" => self.put(shell, draft, index.max(0) as usize),
            "details" => {
                self.show_details = !self.show_details;
                if !self.show_details {
                    self.expanded_installed.clear();
                }
                shell.sound.play(Cue::Cursor);
                let budget = PatchCards::budget(draft);
                self.show_installed(shell, draft, budget.as_ref());
            }
            "card.detail" if index >= 0 => {
                let i = index as usize;
                let installed = PatchCards::installed(draft);
                if self.show_details {
                    // Turning off one card while global details are ON keeps the other cards expanded.
                    self.show_details = false;
                    self.expanded_installed = installed
                        .iter()
                        .enumerate()
                        .filter(|(idx, c)| *idx != i && c.is_some())
                        .map(|(idx, _)| idx)
                        .collect();
                } else if !self.expanded_installed.remove(&i) && installed.get(i).is_some_and(Option::is_some) {
                    self.expanded_installed.insert(i);
                }
                shell.sound.play(Cue::Cursor);
                let budget = PatchCards::budget(draft);
                self.show_installed(shell, draft, budget.as_ref());
            }
            "lib.detail" if index >= 0 => {
                let r = index as usize;
                self.library_expanded = if self.library_expanded == Some(r) { None } else { Some(r) };
                shell.sound.play(Cue::Cursor);
                let budget = PatchCards::budget(draft);
                self.show_library_detail(shell, draft, budget.as_ref());
            }
            "lib.detail-close" => {
                self.library_expanded = None;
                shell.sound.play(Cue::Back);
                let budget = PatchCards::budget(draft);
                self.show_library_detail(shell, draft, budget.as_ref());
            }
            "lib.details" => {
                self.lib_show_details = !self.lib_show_details;
                if self.lib_show_details {
                    self.library_expanded = None;
                }
                shell.sound.play(Cue::Cursor);
                let budget = PatchCards::budget(draft);
                self.show_library(shell, draft, budget.as_ref());
                self.show_library_detail(shell, draft, budget.as_ref());
            }
            "lib.filter-toggle" => {
                self.filter_open = !self.filter_open;
                shell.sound.play(Cue::Cursor);
                let budget = PatchCards::budget(draft);
                self.show_library(shell, draft, budget.as_ref());
            }
            "lib.filter" if index >= 0 => {
                if let Some(&tag) = self.available_filters.get(index as usize) {
                    if let Some(pos) = self.active_filters.iter().position(|&t| t == tag) {
                        self.active_filters.remove(pos);
                    } else {
                        self.active_filters.push(tag);
                    }
                    self.row = 0;
                    self.library_expanded = None;
                    shell.sound.play(Cue::Cursor);
                    self.changed(shell, draft);
                    shell.nav.list_to_top(&ui, "lib.rows");
                }
            }
            "lib.filter-clear" => {
                if !self.active_filters.is_empty() {
                    self.active_filters.clear();
                    self.row = 0;
                    self.library_expanded = None;
                    shell.sound.play(Cue::Back);
                    self.changed(shell, draft);
                    shell.nav.list_to_top(&ui, "lib.rows");
                }
            }
            "lib.sort" => {
                let options = view.get_sorts().iter().map(|s| s.to_string()).collect();
                shell.pick(id, 0, options, self.sort);
            }
            "lib.direction" => {
                self.descending = !self.descending;
                self.row = 0;
                self.library_expanded = None;
                self.changed(shell, draft);
                shell.nav.list_to_top(&ui, "lib.rows");
            }
            "lib.search-fuzzy" | "lib.search-desc" => {
                if id == "lib.search-fuzzy" {
                    shell.set_search_fuzzy_multilang(!shell.settings.search_fuzzy_multilang);
                } else {
                    shell.set_search_match_description(!shell.settings.search_match_description);
                }
                self.row = 0;
                self.library_expanded = None;
                shell.sound.play(Cue::Pick);
                self.changed(shell, draft);
                shell.nav.list_to_top(&ui, "lib.rows");
            }
            "lib.remove" => {
                self.remove(shell, draft, self.slot);
                self.leave_library(shell);
            }
            "lib.up" => self.shift(shell, draft, self.slot, true),
            "lib.down" => self.shift(shell, draft, self.slot, false),
            "lib.close" => self.leave_library(shell),
            "clear" => {
                let empty = PatchCards::installed(draft).iter().all(Option::is_none);
                editor::ask_clear(shell, view.get_clear_question(), empty);
            }
            _ => {}
        }
    }

    fn step(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, _index: i32, by: i32) {
        if id == "lib.sort" {
            self.sort = (self.sort as i32 + by).rem_euclid(SORTS.len() as i32) as usize;
            self.row = 0;
            self.library_expanded = None;
            self.changed(shell, draft);
            let ui = shell.ui();
            shell.nav.list_to_top(&ui, "lib.rows");
        }
    }

    fn choose(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32, choice: i32) {
        match id {
            "lib.sort" => {
                self.sort = (choice.max(0) as usize).min(SORTS.len() - 1);
                self.row = 0;
                self.library_expanded = None;
                self.changed(shell, draft);
                let ui = shell.ui();
                shell.nav.list_to_top(&ui, "lib.rows");
            }
            // A card dragged: where it would land; let go there, it moves (over the library, it is taken out;
            // elsewhere off the list, it goes back).
            "drag-over" if editor::over_library(shell, choice) => editor::show_remove(shell),
            "drag-over" => editor::show_drop(shell, PatchCards::drop_at(shell, draft, index.max(0) as usize, choice), false),
            "drag-drop" => {
                editor::show_drop(shell, None, false);
                if index >= 0 && editor::over_library(shell, choice) {
                    self.remove(shell, draft, index as usize);
                } else if let Some(to) = PatchCards::drop_at(shell, draft, index.max(0) as usize, choice).filter(|&to| to as i32 != index && index >= 0)
                    && self.move_card(shell, draft, index as usize, to)
                {
                    shell.sound.play(Cue::Pick);
                    self.landed += 1;
                    let ui = shell.ui();
                    let view = ui.global::<PatchCardsView>();
                    view.set_landed(to as i32);
                    view.set_landed_seq(self.landed);
                }
            }
            // A library's card dragged: where it would go in (a gap, those from there on shifting; a game with slots,
            // its own slot outlined); let go there, it goes in; anywhere else, nothing.
            "drag-in-over" if index >= 0 => {
                let landing = self.landing(shell, draft, index as usize, choice);
                editor::show_landing(shell, "card", landing.map(|l| l.0), landing.is_some_and(|l| l.1));
            }
            "drag-in-drop" => {
                editor::show_drop(shell, None, false);
                if let Some((at, _)) = self.landing(shell, draft, index.max(0) as usize, choice).filter(|_| index >= 0) {
                    self.insert(shell, draft, index as usize, at);
                }
            }
            _ => {}
        }
    }

    fn edit(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, _index: i32, text: &str, _done: bool) {
        if id != "lib.search" {
            return;
        }
        self.search = text.chars().filter(|c| !c.is_control()).take(SEARCH_LENGTH).collect();
        self.library_expanded = None;
        self.changed(shell, draft);
        // (What the search finds is shown from its top.)
        let ui = shell.ui();
        shell.nav.list_to_top(&ui, "lib.rows");
    }

    /// The pointer on one of the build's cards or the library's: the strip describes it.
    fn hovered(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32, on: bool) {
        let what = match id {
            "card" => Described::Installed(index.max(0) as usize),
            "lib.rows" => Described::Row(index.max(0) as usize),
            _ => return,
        };
        if editor::hover(&mut self.hovered, what, on) {
            let budget = PatchCards::budget(draft);
            self.show_detail(shell, draft, budget.as_ref());
        }
    }

    /// (The strip follows the focus, the last thing moved, until the pointer goes onto another row.)
    fn focused(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32) {
        if self.hovered.take().is_some() && !matches!(id, "card" | "lib.rows") {
            let budget = PatchCards::budget(draft);
            self.show_detail(shell, draft, budget.as_ref());
        }
        let ui = shell.ui();
        let view = ui.global::<PatchCardsView>();
        match id {
            "card" => self.on_card(shell, draft, index.max(0) as usize),
            "lib.rows" => {
                self.in_library = true;
                self.row = index.max(0) as usize;
                self.described = Some(Described::Row(self.row));
                self.notice = None;
                view.set_in_library(true);
                view.set_on_installed(self.on_installed(shell, draft).is_some());
                let budget = PatchCards::budget(draft);
                self.show_detail(shell, draft, budget.as_ref());
            }
            id if id.starts_with("lib.") => {
                view.set_on_installed(false);
                self.in_library = true;
                view.set_in_library(true);
            }
            _ => {}
        }
    }

    /// `[` and `]` on one of the build's cards move it; X, CLEAR.
    fn key(&mut self, shell: &mut Shell, draft: &mut Draft, key: &KeyPress) -> bool {
        if editor::clear_key(shell, key) {
            self.activate(shell, draft, "clear", 0);
            return true;
        }
        if let Some(i) = PatchCards::focused_card(shell) {
            match key.code {
                KeyCode::BracketLeft if !key.repeat => self.shift(shell, draft, i, true),
                KeyCode::BracketRight if !key.repeat => self.shift(shell, draft, i, false),
                KeyCode::BracketLeft | KeyCode::BracketRight => {}
                _ => return false,
            }
            return true;
        }
        false
    }

    /// Delete takes the card out; the pad's north button moves it up.
    fn action(&mut self, shell: &mut Shell, draft: &mut Draft, action: Action) -> bool {
        // (In the library, Del on a card that is in takes it out, as Confirm does.)
        if let (Action::Delete, Some((row, _))) = (action, self.on_installed(shell, draft)) {
            self.put(shell, draft, row);
            return true;
        }
        let Some(i) = PatchCards::focused_card(shell) else { return false };
        match action {
            Action::Delete => self.remove(shell, draft, i),
            Action::Alternate => self.shift(shell, draft, i, true),
            _ => return false,
        }
        true
    }

    /// Esc in the library closes the filter drawer first, then goes back to the build's cards.
    fn back(&mut self, shell: &mut Shell, _draft: &mut Draft) -> bool {
        if self.filter_open {
            self.filter_open = false;
            shell.ui().global::<PatchCardsView>().set_filter_open(false);
            shell.sound.play(Cue::Back);
            return true;
        }
        if shell.nav.focused().is_some_and(|k| k.id.starts_with("lib.")) || shell.ui().global::<PatchCardsView>().get_sheet() {
            self.leave_library(shell);
            return true;
        }
        false
    }

    fn answered(&mut self, shell: &mut Shell, draft: &mut Draft, tag: &str, choice: usize) {
        if editor::cleared(tag, choice) {
            self.clear(shell, draft);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every card of each game has its own number (the game's compat tables'), each number one card's; the library
    /// lists them in that order.
    #[test]
    fn every_card_has_its_own_number() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content"));
        for (content, game, count) in [(saito_match::testing::exe6_content(), "exe6", 117), (saito_match::testing::exe5_content(), "exe5", 112), (saito_match::testing::exe4_content(), "exe4", 133)] {
            let order = crate::builds::order::Order::load(dir, game);
            let collection = collection_of(&content, FIELD).unwrap();
            let mut cards: Vec<((), EntryHandle)> = edit::of_game(&content, game, Registry::Entry, Some(&collection)).into_iter().map(|h| ((), EntryHandle(h))).collect();
            order.entries(&content, &collection, &mut cards);
            let numbers: Vec<u8> = cards.iter().map(|(_, h)| crate::builds::import::card_number(&crate::builds::import::tests::compat(game), content.defs.entry(*h).id()).unwrap_or_else(|| panic!("{game}: {} has no number", content.defs.entry(*h).id()))).collect();
            assert_eq!(numbers.len(), count, "{game}");
            assert!(numbers.windows(2).all(|w| w[0] <= w[1]), "{game}: the library's order is the numbers'");
            let mut distinct = numbers.clone();
            distinct.dedup();
            assert_eq!(numbers.len(), distinct.len(), "{game}: numbers twice");
        }
    }

    /// Each game's cards are a collection the tab finds by the field's type, and each card of it writes lines (an
    /// EXE4 card's from the content's own table, a two-part card's naming its other half), a bug's marked.
    #[test]
    fn each_games_cards_have_lines() {
        for (content, game) in [(saito_match::testing::exe6_content(), "exe6"), (saito_match::testing::exe5_content(), "exe5"), (saito_match::testing::exe4_content(), "exe4")] {
            let collection = collection_of(&content, FIELD).unwrap_or_else(|| panic!("{game}: no cards"));
            let names = crate::games::Names { content: &content, strings: None };
            let cards = edit::of_game(&content, game, Registry::Entry, Some(&collection));
            assert!(cards.len() > 100, "{game}: {} cards", cards.len());
            let none: cards::Named = &|_, _| None;
            // (A card whose every effect is outside a battle (EXE4's PET menu colors) writes none.)
            let written = cards.iter().filter(|&&h| !cards::lines(&names, EntryHandle(h), None, none).unwrap_or_default().is_empty()).count();
            assert!(written * 10 > cards.len() * 9, "{game}: {written} of {} cards write lines", cards.len());
            if game == "exe4" {
                let pair = saito_match::ids::entry(&content, game, &collection, "074-triple-supporter-1-2").unwrap();
                let lines = cards::lines(&names, pair, None, none).unwrap();
                let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
                assert_eq!(texts, ["2に{pair.card}があるとき", "ラッシュ・ビート・タンゴ", "サポートバグを消す"]);
                assert_eq!(lines.iter().map(|l| l.bug).collect::<Vec<_>>(), [false, false, true]);
            }
        }
    }

    /// The Bass-Cross MegaMan card is one card of each game whose lines are the build's version's (the user: "it's
    /// actually just the same card, but with different effects depending on version of the game"): the effects of no
    /// version's, and those of the build's. (The charge lines are the Legacy Collection's, which writes the B button's
    /// icon in EXE6's Falzar line and in both of EXE5's, as the content's mark Ⓑ.)
    #[test]
    fn bass_cross_megamans_lines_are_the_versions() {
        for (content, game, versions) in [
            (saito_match::testing::exe6_content(), "exe6", [("gregar", ["HP+200", "ノーマルボディ", "メガフォルダ-2", "スーパーアーマー", "トリプルバスター", "BためSバスター"]), ("falzar", ["HP+20%", "ノーマルボディ", "メガフォルダ-2", "フロートシューズ", "トリプルバスター", "ⒷためヘルズR"])]),
            (saito_match::testing::exe5_content(), "exe5", [("protoman", ["HP+200", "ノーマルボディ", "メガフォルダ-2", "スーパーアーマー", "トリプルバスター", "ⒷためSバスター"]), ("colonel", ["HP+20%", "ノーマルボディ", "メガフォルダ-2", "フロートシューズ", "トリプルバスター", "ⒷためヘルズR"])]),
        ] {
            let collection = collection_of(&content, FIELD).unwrap();
            let card = saito_match::ids::entry(&content, game, &collection, "bass-cross-megaman").unwrap_or_else(|| panic!("{game}: one Bass-Cross MegaMan"));
            let names = crate::games::Names { content: &content, strings: None };
            let none: cards::Named = &|_, _| None;
            for (version, want) in versions {
                let lines = cards::lines(&names, card, Some(version), none).unwrap();
                let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
                assert_eq!(texts, want, "{game} {version}");
            }
        }
    }

    /// EXE5 Piranha resolves to the `exe5:piranha` tip key while other cards and games keep distinct keys (`S-212`).
    #[test]
    fn card_tip_key_identifies_exe5_piranha() {
        let exe5 = saito_match::testing::exe5_content();
        let collection5 = collection_of(&exe5, FIELD).unwrap();
        let piranha = saito_match::ids::entry(&exe5, "exe5", &collection5, "piranha").unwrap();
        let bass5 = saito_match::ids::entry(&exe5, "exe5", &collection5, "bass-cross-megaman").unwrap();
        assert_eq!(PatchCards::card_tip_key(&exe5, "exe5", piranha), "exe5:piranha");
        assert_eq!(PatchCards::card_tip_key(&exe5, "exe5", bass5), "exe5:bass-cross-megaman");

        let exe6 = saito_match::testing::exe6_content();
        let collection6 = collection_of(&exe6, FIELD).unwrap();
        let airman6 = saito_match::ids::entry(&exe6, "exe6", &collection6, "airman").unwrap();
        assert_eq!(PatchCards::card_tip_key(&exe6, "exe6", airman6), "exe6:airman");
    }
}
