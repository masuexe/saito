//! The Navi tab of a build's editor (docs/design/app-ui.md §6, "Navi"): the game's navis as cards, the build's
//! navi beside them (the face its round starts with, its HP then, its element), under it the build's other choices
//! (the game's builds data's: Light or Dark, of the game's own navi alone), each a segmented control of its presets
//! (docs/design/app-ui.md §2.63), then the selector of the forms the build has (docs/design/versions.md §2.1; the
//! user: "you probably need to have some kind of soul and cross and cybeast selector in the editor now right?":
//! `Builds::form_choices`).
//!
//! The selector: each fact of forms the build chooses, by its name in the game's rulesets' words (EXE6's "Beast
//! form", the user: "instead of "Cybeasts" in bn6 it should really be just "Beast form""), its forms in the battle's
//! order, both versions' (EXE6's Cybeast at its head, Gregar's or Falzar's, one always chosen; then its Crosses, as
//! many as the Cross window offers; EXE4's and EXE5's souls, as many as the soul button's list), each a row of the
//! editor's lists (the user: "the rows in the editor are too tall, they should match the height of the regular
//! editor"): checked where it is the build's, its face, its name, and the mark of the version it is one's own (the
//! user: "you should indicate in the editor version exclusives"). Enter, a click or a tap on one chooses it, or takes
//! it out of a list (`Builds::choose_form`). A list has ALL and NONE (docs/design/app-ui.md §2.69; the user: "the
//! souls/crosses should be able to select all/none") on each version's head, or on its heading where it shows no
//! versions: that group's forms put in while the list has room, the rest refused, or taken out (`Builds::choose_forms`,
//! one change). What is wrong with the build is marked where it is (docs/design/app-ui.md
//! §2.66; the user: "if there's a problem with e.g. crosses or souls there's nowhere in the ui that shows it"): a
//! fact's heading in the error red where it has a problem, and a form of the build's a problem is about, its name; a
//! form the ruleset doesn't allow says so at its row's end, as a library's row does, and isn't put in (nor a navi it
//! doesn't allow chosen; ALL leaves it out: docs/design/app-ui.md §2.68). The tab has no strip (the user:
//! "i don't like having an info thing on the navi view, it's redundant"): what the build's problems have against the
//! form under the cursor or the pointer, the ruleset's among them (its own: one the ruleset holds back, a version's
//! in a build that mixes versions; then its fact's about no form of it), else against the navi (and the build where
//! no tab shows what it is about), is said on a line under the navi's facts, kept for it, so nothing moves when
//! one appears (the user: "error messages for beast form/crosses ends up shifting layout"). The lists are the game's
//! own navi's alone; the Cybeast is every navi's (MstrCros plays its version's Crosses).
//!
//! Choosing a navi is `Draft::choose_navi` (saito-match's `Builds::set_navi`, with what is the game's own
//! navi's alone kept aside in the build's file); a choice's preset is `Builds::take_preset`.
//!
//! On a phone the grid is a sheet from the bottom (`NaviOverlay`), which the navi's card on the tab opens
//! (`navi-pick`): a navi chosen in it, a tap on the shade or Back shuts it, the focus back on the card. The selector's
//! rows are one to a row there too, their names whole, scrolling in the room the panel has.

use crate::builds::overview::{ability_list, bug_line, items, overview_stats, source, stat_line, stat_name};
use crate::builds::{cards, grid};
use crate::screens::builds::editor::{self, Draft, Tab};
use crate::shell::Shell;
use saito_battle::Content;
use saito_battle::content::{Element, PlayerFact};
use saito_content_api::{EntryHandle, FormHandle, NaviHandle, Registry};
use saito_match::Wrong;
use saito_match::check::Problem;
use saito_match::facts;
use saito_match::ruleset::Item;
use saito_ui::{BuildWords, EditorTab, NaviCard, NaviChoice, NaviForm, NaviFormGroup, NaviPatchCard, NaviView, SheetProgram, StatLine};
use slint::{ComponentHandle, Model, ModelRc, VecModel};

#[derive(Default)]
pub struct Navi {
    /// The game's navis, as the grid has them.
    navis: Vec<NaviHandle>,
    /// The selector's forms, each with the fact it is of, in the focus order.
    forms: Vec<(String, FormHandle)>,
    /// What each ALL and NONE of the selector is of (their focus keys' index): a fact of forms, and its version's
    /// group's forms (or the whole list's, where it shows no versions).
    sets: Vec<(String, Vec<FormHandle>)>,
    /// The form the pointer is on (its place in the focus order), whose problems the fault's line says in place of the
    /// focused one's (`editor::hover`).
    hovered: Option<usize>,
    /// On sideways phone with multiple navis: 0 = Overview (default), 1 = Navi grid.
    sideways_tab: i32,
}

/// Whether problem `problem` of the build's fact `fact` of forms (`chosen`, in order) is about form `form`: a form the
/// ruleset doesn't allow, one of a version's in a build that mixes versions, or the entry it names.
fn about(problem: &Problem, fact: &str, chosen: &[FormHandle], form: FormHandle) -> bool {
    match &problem.what {
        Wrong::NotAllowed { registry: Registry::Form, item, .. } => item.def == form.0,
        Wrong::Mixed { items, .. } => items.contains(&(Registry::Form, Item::of(form.0))),
        _ => problem.field.as_deref() == Some(fact) && problem.entry.and_then(|e| chosen.get(e)) == Some(&form),
    }
}

/// The phone's sheet of the navis: its controls' prefix, and its cards' name.
const SHEET: &str = "sheet.";
const SHEET_NAVI: &str = "sheet.navi";

impl Navi {
    /// The navi's fact, by its setup field's name.
    fn navi_fact(content: &Content) -> Vec<String> {
        content.defs.fact_name(PlayerFact::Navi).map(str::to_string).into_iter().collect()
    }

    /// What the line under the navi's facts says (docs/design/app-ui.md §2.66, §2.70): what the build's problems have
    /// against the form under the pointer or the cursor, the ruleset's among them, where they have anything; else
    /// against the navi, and the build where no tab shows what it is about. Empty: the note.
    fn show_fault(&self, shell: &Shell, draft: &Draft) {
        let content = draft.content();
        let focused = shell.nav.focused().filter(|k| k.id == "form").map(|k| k.index.max(0) as usize);
        let of_form: Vec<&Problem> = match self.hovered.or(focused).and_then(|i| self.forms.get(i)) {
            Some((fact, form)) => {
                let picked = draft.kit.builds.chosen_forms(content, draft.side(), fact);
                // (Its own problems, then its fact's that are about no form of it: a fact a build made by hand states
                // wrong, which every form of it says.)
                let of_fact: Vec<&Problem> = draft.checked.problems.iter().filter(|p| draft.facts_of(p).contains(fact)).collect();
                let own = of_fact.iter().copied().filter(|p| about(p, fact, &picked, *form));
                let unplaced = of_fact.iter().copied().filter(|p| !picked.iter().any(|&f| about(p, fact, &picked, f)));
                own.chain(unplaced).collect()
            }
            None => Vec::new(),
        };
        let problems = if of_form.is_empty() { draft.pane_problems(&Navi::navi_fact(content), true) } else { of_form };
        shell.ui().global::<NaviView>().set_fault(draft.line(shell, problems).into());
    }

    /// The phone's sheet of the navis opens, the focus on the build's navi's card.
    fn open_sheet(&mut self, shell: &mut Shell, draft: &Draft) {
        if self.navis.len() <= 1 {
            return;
        }
        let at = self.navis.iter().position(|&n| n == draft.side().navi(draft.content())).unwrap_or(0);
        shell.ui().global::<NaviView>().set_sheet(true);
        shell.nav.open(SHEET, crate::nav::Key::new(SHEET_NAVI, at as i32));
    }

    /// The sheet shuts (if it is open), the focus back where it was under it: on the navi's card.
    fn close_sheet(&mut self, shell: &mut Shell) {
        let ui = shell.ui();
        let view = ui.global::<NaviView>();
        if view.get_sheet() {
            view.set_sheet(false);
            shell.nav.close(SHEET);
        }
    }
}

impl Tab for Navi {
    fn id(&self) -> EditorTab {
        EditorTab::Navi
    }

    /// The navi, its base HP (where customizable), and the forms the build chooses.
    fn fields(&self, content: &Content) -> Vec<String> {
        let navi = content.defs.fact_name(PlayerFact::Navi).map(str::to_string);
        let hp = content.defs.fact_name(PlayerFact::BaseHp).map(str::to_string);
        navi.into_iter().chain(hp).chain(saito_match::facts::form_facts(content).iter().map(|f| f.name.to_string())).collect()
    }

    fn main(&self) -> &'static str {
        "navi"
    }

    fn show(&mut self, shell: &mut Shell, draft: &mut Draft) {
        // (A phone turned sideways has the grid beside the panel: its sheet shuts.)
        if !shell.scale.phone {
            self.close_sheet(shell);
        }
        let content = draft.content().clone();
        let kit = draft.kit.clone();
        self.navis = saito_match::navis(&content, &kit.game);
        self.navis.sort_by_key(|&n| kit.order.navi_rank(&content, n));
        let chosen = draft.side().navi(&content);
        let ui = shell.ui();
        let view = ui.global::<NaviView>();
        let face = kit.pictures.build_face(chosen, &draft.checked);
        let sharp = shell.settings.sharp_hud;
        let frames = if content.game() == "exe45" || matches!(face, saito_match::build::Face::Sprite(..)) {
            kit.pictures.navi_idle(&face)
        } else if let Some(preview) = draft.checked.battle_preview() {
            kit.pictures.battle_idle(&preview, false)
        } else {
            kit.pictures.navi_idle(&face)
        };
        let emblem = if content.game() == "exe45" {
            kit.pictures.navi_with_sharp(chosen, sharp)
        } else {
            Default::default()
        };
        // (Its stats as the overview says them: HP, then those of its game's rules' own it has.)
        let side = draft.side().clone();
        let overview = draft.checked.overview(&content, &side);
        let offered = kit.builds.choices_of(&content, draft.side());
        draft.with_words(shell, |words| {
            let names = words.names;
            // (A navi the build's ruleset doesn't allow is marked: the navi fact's category.)
            let navi_fact = content.defs.fact_name(PlayerFact::Navi).unwrap_or_default();
            let cards: Vec<NaviCard> = self
                .navis
                .iter()
                .map(|&n| NaviCard {
                    name: names.navi(n).into(),
                    face: kit.pictures.navi_with_sharp(n, sharp),
                    chosen: n == chosen,
                    banned: !draft.allows(navi_fact, n.0),
                })
                .collect();
            view.set_navis(ModelRc::new(VecModel::from(cards)));
            view.set_name(names.navi(chosen).into());
            let stats: Vec<StatLine> = match &overview {
                Some(o) => std::iter::once(stat_line(String::new(), o.hp))
                    .chain(o.members.iter().filter(|(m, _)| *m == 0).flat_map(|(_, s)| s).map(|s| stat_line(stat_name(words, s), s.stat)))
                    .collect(),
                None => vec![StatLine::default()],
            };
            view.set_stats(ModelRc::new(VecModel::from(stats)));
            // Each of the game's choices the build's navi has (a navi with none of one has nothing in its place): its
            // presets by their names in the game's strings, in capitals, a segment each, and the one the build is on.
            let choices: Vec<NaviChoice> = kit
                .builds
                .choices
                .iter()
                .enumerate()
                .filter(|(_, c)| offered.iter().any(|o| o.id == c.id))
                .filter_map(|(i, c)| {
                    let now = kit.builds.preset_of(&content, draft.side(), &c.id)?;
                    let label = crate::builds::choice_label(names, c).unwrap_or_default();
                    let (columns, split, order, centered) = choice_layout(c);
                    let presets: Vec<slint::SharedString> = order.iter().map(|&idx| crate::builds::preset_name(names, &content.defs.navi(chosen).key, c, &c.presets[idx]).into()).collect();
                    let chosen = order.iter().position(|&idx| c.presets[idx].id == now.id).unwrap_or(0) as i32;
                    Some(NaviChoice { label: label.into(), presets: ModelRc::new(VecModel::from(presets)), chosen, index: i as i32, columns, split, centered })
                })
                .collect();
            view.set_choices(ModelRc::new(VecModel::from(choices)));
            if let Some((min, max)) = kit.builds.base_hp_range(&content, draft.side()) {
                let hp = kit.builds.base_hp(&content, draft.side()).unwrap_or(max);
                view.set_has_base_hp(true);
                view.set_base_hp(hp.to_string().into());
                view.set_base_hp_min(hp <= min);
                view.set_base_hp_max(hp >= max);
            } else {
                view.set_has_base_hp(false);
                view.set_base_hp(Default::default());
                view.set_base_hp_min(false);
                view.set_base_hp_max(false);
            }
            let own = saito_match::first_navi(&content, &kit.game);
            view.set_own(own.map(|n| names.navi(n)).unwrap_or_default().into());
            view.set_other_navi(show_other_navi_note(&content, &kit.game, chosen));

            // Combined build overview (NaviCust + Patch cards merged, S-175).
            let say = ui.global::<BuildWords>();
            let mut weapons: Vec<StatLine> = Vec::new();
            if let Some(o) = &overview {
                if let Some(cs) = &o.charge_shot {
                    weapons.push(StatLine { label: say.invoke_charge_shot(), value: source(words, cs).into(), added: Default::default(), meter: false });
                }
                if let Some(bb) = &o.b_button {
                    weapons.push(StatLine { label: say.invoke_b_button(), value: source(words, bb).into(), added: Default::default(), meter: false });
                }
                if let Some(bs) = &o.back_special {
                    let label = if content.rules().extra_buttons() { "Y".into() } else { say.invoke_back_special() };
                    weapons.push(StatLine { label, value: source(words, bs).into(), added: Default::default(), meter: false });
                }
            }
            view.set_weapons(ModelRc::new(VecModel::from(weapons)));
            view.set_overview_stats(ModelRc::new(VecModel::from(overview_stats(words, overview.as_ref()))));
            let overview_abilities: Vec<String> = overview.as_ref().map_or_else(Vec::new, |o| ability_list(words, &o.abilities));
            view.set_overview_abilities(items(overview_abilities));
            let overview_bugs: Vec<String> = overview.iter().flat_map(|o| o.bugs.iter().map(move |b| bug_line(words, o, b))).collect();
            view.set_overview_bugs(items(overview_bugs));

            let own_navi = content.navi(chosen).changes_form();
            let has_navicust = own_navi && facts::takes(&content, grid::PIECES_FIELD);
            let programs: Vec<SheetProgram> = if has_navicust {
                grid::programs(&content, &side)
                    .into_iter()
                    .map(|(piece, color, copies)| SheetProgram { name: names.entry(EntryHandle(piece)).into(), tone: grid::tone(color.as_deref()), copies: copies as i32 })
                    .collect()
            } else {
                Vec::new()
            };
            view.set_overview_has_navicust(has_navicust);
            view.set_overview_programs(ModelRc::new(VecModel::from(programs)));

            let has_patch_cards = own_navi && facts::takes(&content, facts::PATCH_CARDS);
            let slots = kit.builds.slots.as_ref().filter(|s| s.field == facts::PATCH_CARDS);
            let budget = overview.as_ref().and_then(|o| o.budget(facts::PATCH_CARDS));
            let held = if has_patch_cards { cards::held(&kit.builds, &content, &side, facts::PATCH_CARDS) } else { Vec::new() };
            let ordered_cards = build_ordered_patch_cards(
                &content,
                &held,
                slots,
                budget,
                &draft.checked.problems,
                |h, variant| match variant {
                    Some(v) => say.invoke_card_variant(names.entry(h).into(), kit.version_name(names, v).into()),
                    None => names.entry(h).into(),
                },
                |cost| say.invoke_megabytes(cost),
            );
            let (cards_budget, cards_over) = patch_cards_budget_summary(has_patch_cards, budget, slots.is_some(), ordered_cards.len(), held.len());
            view.set_overview_has_patch_cards(has_patch_cards);
            view.set_overview_cards_budget(cards_budget);
            view.set_overview_cards_over(cards_over);
            view.set_overview_cards(ModelRc::new(VecModel::from(ordered_cards)));
        });
        // The selector: each fact of forms the build chooses, named as the game's rulesets name it ("CROSSES"), with how
        // many it has of its room (none said of the one always chosen), in the error red where it has a problem; its
        // forms checked where they are the build's, under their versions' heads, a form's name in the error red where a
        // problem is about it, and "Not allowed" at the end of one the ruleset holds back.
        let choices = kit.builds.form_choices(&content, draft.side());
        self.forms = choices.iter().flat_map(|c| c.forms.iter().map(|&f| (c.fact.clone(), f))).collect();
        // (One column of rows, a phone's too, upright or sideways: two to a row there cut the names.)
        let (phone, one_column) = (shell.scale.phone, shell.scale.handheld());
        let mut sets: Vec<(String, Vec<FormHandle>)> = Vec::new();
        let groups: Vec<NaviFormGroup> = draft.with_words(shell, |words| {
            let mut at = 0;
            choices
                .iter()
                .map(|c| {
                    let chosen = kit.builds.chosen_forms(&content, draft.side(), &c.fact);
                    let problems: Vec<&Problem> = draft.checked.problems.iter().filter(|p| draft.facts_of(p).contains(&c.fact)).collect();
                    // (Grouped by version, in the groups' order, the battle's within each, as `form_choices` sorts
                    // them, those of none last: each group headed by its version's name, its rows from a row of
                    // their own. Where each of two versions has one form, as EXE6's Beast form's GBeast and FBeast,
                    // a desktop has the two groups side by side, a column each, one row under their heads; a phone
                    // one over the other, as half its width cuts their names.)
                    let versions: Vec<Option<String>> = c.forms.iter().map(|f| content.defs.forms.get(f.index()).and_then(|d| d.record.version.clone())).collect();
                    let side_by_side = !one_column && versions.len() == 2 && versions[0].is_some() && versions[1].is_some() && versions[0] != versions[1];
                    // (A list's ALL and NONE: on each version's head where its forms are grouped by version, a group of
                    // none's too, else on the fact's heading; whether each would do anything, ALL where the list has
                    // room for one of them it lacks that the ruleset allows, NONE where it has one. A fact of one form has
                    // none.)
                    let mut set_of = |forms: Vec<FormHandle>| -> (i32, bool, bool) {
                        if c.one {
                            return (-1, false, false);
                        }
                        let all = chosen.len() < c.room && forms.iter().any(|f| !chosen.contains(f) && draft.allows(&c.fact, f.0));
                        let none = forms.iter().any(|f| chosen.contains(f));
                        sets.push((c.fact.clone(), forms));
                        (sets.len() as i32 - 1, all, none)
                    };
                    let by_version = versions.iter().any(Option::is_some);
                    let whole = if by_version { (-1, false, false) } else { set_of(c.forms.clone()) };
                    let mut forms: Vec<NaviForm> = Vec::new();
                    let (mut rows, mut heads, mut first_row, mut place) = (0, 0, 0, 0);
                    let mut last: Option<Option<String>> = None;
                    for (n, (&f, version)) in c.forms.iter().zip(versions.clone()).enumerate() {
                        let tag = kit.version_tag_of(words.names, Registry::Form, &Item::of(f.0));
                        let starts = last.as_ref() != Some(&version);
                        let (set, all, none) = if starts && by_version {
                            set_of(c.forms.iter().zip(&versions).skip(n).take_while(|(_, v)| **v == version).map(|(&f, _)| f).collect())
                        } else {
                            (-1, false, false)
                        };
                        if starts && !side_by_side {
                            // (A group of none after the versions' has a head's room, and no name.)
                            if version.is_some() || last.is_some() {
                                heads += 1;
                            }
                            first_row = rows;
                            place = 0;
                        }
                        last = Some(version);
                        let (column, row) = if side_by_side { (n as i32, 0) } else { (0, first_row + place) };
                        if side_by_side {
                            heads = 1;
                        }
                        rows = rows.max(row + 1);
                        forms.push(NaviForm {
                            face: kit.pictures.face(f),
                            name: words.names.form(f).into(),
                            head: if starts { tag } else { Default::default() },
                            column,
                            row,
                            heads,
                            chosen: chosen.contains(&f),
                            flagged: problems.iter().any(|p| about(p, &c.fact, &chosen, f)),
                            banned: !draft.allows(&c.fact, f.0),
                            set,
                            span: 1,
                            all,
                            none,
                        });
                        place += 1;
                    }
                    let name = words.names.text(saito_match::ruleset::TEXT_TABLE, &format!("category.{}", c.fact)).unwrap_or_else(|| c.fact.clone());
                    let count = if c.one { String::new() } else { format!("{}/{}", chosen.len(), c.room) };
                    let columns = if side_by_side { 2 } else { 1 };
                    let group = NaviFormGroup {
                        name: name.into(),
                        count: count.into(),
                        flagged: !problems.is_empty(),
                        columns,
                        rows,
                        heads,
                        forms: ModelRc::new(VecModel::from(forms)),
                        at,
                        set: whole.0,
                        all: whole.1,
                        none: whole.2,
                    };
                    at += c.forms.len() as i32;
                    group
                })
                .collect()
        });
        self.sets = sets;
        view.set_form_groups(ModelRc::new(VecModel::from(groups)));
        let (ruleset, missing) = draft.ruleset_shown(shell);
        view.set_ruleset(ruleset.into());
        view.set_ruleset_missing(missing);
        view.set_face_offset(crate::builds::overview::mugshot_offset(&frames.row_data(0).unwrap_or_default()));
        view.set_frames(frames);
        view.set_emblem(emblem);
        let element = navi_element(&content, chosen, draft.checked.stats());
        view.set_element(kit.pictures.element(content.element_family(element), shell.settings.hd_chip_art));
        if self.navis.len() <= 1 {
            self.sideways_tab = 0;
            self.close_sheet(shell);
        }
        view.set_sideways_tab(self.sideways_tab);
        // (The focus starts on the build's navi's card where the grid is shown, else on the phone card or first control.)
        let phone_picker = phone && self.navis.len() > 1;
        let known = ["navi", "navi-pick", "sideways-tab", "form", "forms-all", "forms-none", "choice", "base-hp", "base-hp-step", "tab", "ruleset", "ruleset-edit", "practice"];
        if shell.nav.focused().is_none_or(|k| (!known.contains(&k.id.as_str()) && !k.id.starts_with(SHEET)) || (!phone_picker && k.id == "navi-pick")) {
            if phone_picker {
                shell.nav.focus("navi-pick", 0);
            } else if shell.scale.sideways {
                if self.navis.len() > 1 {
                    shell.nav.focus("sideways-tab", 0);
                } else if !self.forms.is_empty() {
                    shell.nav.focus("form", 0);
                } else {
                    shell.nav.focus("tab", 0);
                }
            } else if self.navis.len() > 1 {
                if let Some(at) = self.navis.iter().position(|&n| n == chosen) {
                    shell.nav.focus("navi", at as i32);
                }
            } else if !offered.is_empty() {
                shell.nav.focus("choice", 0);
            } else if !self.forms.is_empty() {
                shell.nav.focus("form", 0);
            } else {
                shell.nav.focus("tab", 0);
            }
        }
        self.show_fault(shell, draft);
    }

    fn hide(&mut self, shell: &mut Shell, _draft: &mut Draft) {
        self.hovered = None;
        self.close_sheet(shell);
    }

    /// The pointer came onto a form's row, or left it: the fault's line says the form's problems while the pointer is
    /// on it.
    fn hovered(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32, on: bool) {
        if id != "form" {
            return;
        }
        if editor::hover(&mut self.hovered, index.max(0) as usize, on) {
            self.show_fault(shell, draft);
        }
    }

    /// (The fault's line follows the focus, the last thing moved, until the pointer goes onto another form.)
    fn focused(&mut self, shell: &mut Shell, draft: &mut Draft, _id: &str, _index: i32) {
        self.hovered = None;
        self.show_fault(shell, draft);
    }

    fn activate(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32) {
        match id {
            // (A navi the build's ruleset doesn't allow is refused: docs/design/app-ui.md §2.68. A phone's sheet stays
            // open for another; one chosen shuts it.)
            "navi" | SHEET_NAVI => {
                let Some(&navi) = self.navis.get(index.max(0) as usize) else { return };
                let navi_fact = Navi::navi_fact(draft.content());
                if navi != draft.side().navi(draft.content()) && navi_fact.first().is_some_and(|f| !draft.allows(f, navi.0)) {
                    return shell.sound.play(crate::sound::Cue::Refused);
                }
                self.close_sheet(shell);
                if draft.choose_navi(navi) {
                    self.show(shell, draft);
                }
            }
            // (A phone: the navi's card opens the grid's sheet; a tap on the shade shuts it.)
            "navi-pick" => self.open_sheet(shell, draft),
            "sheet.close" => self.close_sheet(shell),
            "sideways-tab" => {
                if self.navis.len() > 1 {
                    self.sideways_tab = if self.sideways_tab == 0 { 1 } else { 0 };
                    shell.sound.play(crate::sound::Cue::Pick);
                    self.show(shell, draft);
                }
            }
            // (A form of the selector: chosen, or in a list taken out. One the ruleset doesn't allow is refused where it
            // would go in; one the build has can be taken out.)
            "form" => {
                let Some((fact, form)) = self.forms.get(index.max(0) as usize).cloned() else { return };
                let has = draft.kit.builds.chosen_forms(draft.content(), draft.side(), &fact).contains(&form);
                if !has && !draft.allows(&fact, form.0) {
                    return shell.sound.play(crate::sound::Cue::Refused);
                }
                if draft.choose_form(&fact, form) {
                    shell.sound.play(crate::sound::Cue::Pick);
                    self.show(shell, draft);
                } else {
                    shell.sound.play(crate::sound::Cue::Refused);
                }
            }
            // (ALL or NONE of a version's group of forms, or of a whole list: as many put in as the list has room for,
            // in order, and the rest refused, those the ruleset doesn't allow among them; or all taken out. One
            // change.)
            "forms-all" | "forms-none" => {
                let Some((fact, mut forms)) = self.sets.get(index.max(0) as usize).cloned() else { return };
                let all = id == "forms-all";
                let mut banned = 0;
                if all {
                    let has = draft.kit.builds.chosen_forms(draft.content(), draft.side(), &fact);
                    banned = forms.iter().filter(|f| !has.contains(f) && !draft.allows(&fact, f.0)).count();
                    forms.retain(|f| draft.allows(&fact, f.0));
                }
                let (changed, left) = draft.choose_forms(&fact, &forms, all);
                let left = left + banned;
                let cue = if changed && left == 0 { crate::sound::Cue::Pick } else { crate::sound::Cue::Refused };
                shell.sound.play(cue);
                if changed {
                    self.show(shell, draft);
                }
            }
            // (Enter on a choice takes its next preset, after the last its first: of two, the other.)
            "choice" => {
                if let Some(at) = preset_at(draft, index) {
                    take(self, shell, draft, index, at + 1);
                }
            }
            // (Step buttons for base HP: -20, -1, +1, +20.)
            "base-hp-step" => {
                let delta = match index {
                    0 => -20,
                    1 => -1,
                    2 => 1,
                    3 => 20,
                    _ => return,
                };
                if step_base_hp(draft, delta) {
                    shell.sound.play(crate::sound::Cue::Pick);
                    self.show(shell, draft);
                } else {
                    shell.sound.play(crate::sound::Cue::Refused);
                }
            }
            _ => {}
        }
    }

    fn edit(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, _index: i32, text: &str, done: bool) {
        if id != "base-hp" {
            return;
        }
        let kit = draft.kit.clone();
        let Some((min, max)) = kit.builds.base_hp_range(draft.content(), draft.side()) else { return };
        let digits: String = text.chars().filter(|c| c.is_ascii_digit()).take(4).collect();
        if !done {
            shell.ui().global::<NaviView>().set_base_hp(digits.clone().into());
            if let Ok(n) = digits.parse::<u16>()
                && n >= min
                && n <= max
                && set_base_hp(draft, n)
            {
                let view_text = digits;
                self.show(shell, draft);
                shell.ui().global::<NaviView>().set_base_hp(view_text.into());
            }
            return;
        }
        let target = digits
            .parse::<u32>()
            .ok()
            .map(|n| n.clamp(min as u32, max as u32) as u16)
            .unwrap_or_else(|| kit.builds.base_hp(draft.content(), draft.side()).unwrap_or(max));
        let _ = set_base_hp(draft, target);
        self.show(shell, draft);
    }

    /// Left or Right on a choice or sideways pane switch: its preset that way, none past its ends.
    fn step(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32, by: i32) {
        if id == "sideways-tab" {
            let to = (self.sideways_tab + by).clamp(0, 1);
            if to != self.sideways_tab && self.navis.len() > 1 {
                self.sideways_tab = to;
                shell.sound.play(crate::sound::Cue::Pick);
                self.show(shell, draft);
            }
            return;
        }
        if id != "choice" {
            return;
        }
        let Some(at) = preset_at(draft, index) else { return };
        let count = draft.kit.builds.choices.get(index.max(0) as usize).map_or(0, |c| c.presets.len() as i32);
        let to = (at + by).clamp(0, count - 1);
        if to != at {
            take(self, shell, draft, index, to);
        }
    }

    /// A click or a tap on a choice's segment (or sideways pane switch).
    fn choose(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32, choice: i32) {
        if id == "sideways-tab" {
            let to = choice.clamp(0, 1);
            if to != self.sideways_tab && self.navis.len() > 1 {
                self.sideways_tab = to;
                shell.sound.play(crate::sound::Cue::Pick);
                self.show(shell, draft);
            }
            return;
        }
        if id == "choice" {
            take(self, shell, draft, index, choice);
        }
    }

    /// Back on a phone's sheet of the navis shuts it.
    fn back(&mut self, shell: &mut Shell, _draft: &mut Draft) -> bool {
        if !shell.ui().global::<NaviView>().get_sheet() {
            return false;
        }
        self.close_sheet(shell);
        true
    }
}

/// Whether the Navi tab should show the "NaviCust and patch cards are <own> only." note (`S-390`).
/// Only applies to games that actually support NaviCust or patch cards and have a non-own navi chosen.
fn show_other_navi_note(content: &Content, game: &str, chosen: NaviHandle) -> bool {
    let has_own_only_customization =
        facts::takes(content, grid::PIECES_FIELD) || facts::takes(content, facts::PATCH_CARDS);
    has_own_only_customization && saito_match::first_navi(content, game).is_some_and(|n| n != chosen)
}

/// Visual layout for a build choice: `(columns, split, preset_order, centered)`.
/// EXE2's `style_type` groups the four elemental styles (`guts`, `custom`, `team`, `shield`) into a 2×2 left box
/// and `normal` / `hub` into a 1×2 right box, while keeping `presets[0]` (`normal`) as the build default.
/// OSS's `character` switcher centers its heading and segmented control horizontally (`S-345`).
fn choice_layout(choice: &saito_match::build::Choice) -> (i32, i32, Vec<usize>, bool) {
    if choice.id == "style_type"
        && choice.presets.len() == 6
        && choice.presets[0].id == "normal"
        && choice.presets[5].id == "hub"
    {
        return (3, 4, vec![1, 2, 3, 4, 0, 5], false);
    }
    let columns = if choice.presets.len() >= 4 { 4 } else { 0 };
    let centered = choice.id == "character" && columns == 0;
    (columns, 0, (0..choice.presets.len()).collect(), centered)
}

/// Which of choice `index`'s displayed slots the build is on (None: the build's navi has none of the choice).
fn preset_at(draft: &Draft, index: i32) -> Option<i32> {
    let kit = &draft.kit;
    let choice = kit.builds.choices.get(index.max(0) as usize)?;
    let now = kit.builds.preset_of(draft.content(), draft.side(), &choice.id)?;
    let (_, _, order, _) = choice_layout(choice);
    Some(order.iter().position(|&idx| choice.presets[idx].id == now.id).unwrap_or(0) as i32)
}

/// The build takes the preset at displayed slot `preset` of choice `index` (past the last, the first), and the tab shows it.
fn take(tab: &mut Navi, shell: &mut Shell, draft: &mut Draft, index: i32, preset: i32) {
    let kit = draft.kit.clone();
    let Some(choice) = kit.builds.choices.get(index.max(0) as usize) else { return };
    let (_, _, order, _) = choice_layout(choice);
    let slot = preset.rem_euclid(order.len().max(1) as i32) as usize;
    let Some(next) = order.get(slot).and_then(|&idx| choice.presets.get(idx)) else { return };
    let changed = draft.edit(|content, side| {
        let before = side.clone();
        match kit.builds.take_preset(content, side, &choice.id, &next.id) {
            Ok(()) => *side != before,
            Err(why) => {
                crate::errors::log("taking a build's preset", &why);
                false
            }
        }
    });
    if changed {
        shell.sound.play(crate::sound::Cue::Pick);
        tab.show(shell, draft);
    }
}

/// Set the build's base HP to `hp` (within its legal range). Returns whether it changed.
fn set_base_hp(draft: &mut Draft, hp: u16) -> bool {
    let kit = draft.kit.clone();
    draft.edit(|content, side| {
        let before = side.clone();
        match kit.builds.set_base_hp(content, side, hp) {
            Ok(()) => *side != before,
            Err(why) => {
                crate::errors::log("setting a build's base HP", &why);
                false
            }
        }
    })
}

/// Element shown in the Navi header, matching `saito_battle::kinds::player::update_element`:
/// non-form-changing navis always use their own `NaviDef.element`, while form-changing navis
/// (MegaMan) reflect `NaviStats.element` from Styles, Armors, or Patch Card bodies.
fn navi_element(content: &Content, chosen: NaviHandle, stats: Option<&saito_battle::NaviStats>) -> Element {
    if content.navi(chosen).changes_form() {
        stats
            .and_then(|s| match s.element & 0x0F {
                0 => Some(Element::Null),
                1 => Some(Element::Fire),
                2 => Some(Element::Aqua),
                3 => Some(Element::Elec),
                4 => Some(Element::Wood),
                _ => None,
            })
            .unwrap_or(content.navi(chosen).element)
    } else {
        content.navi(chosen).element
    }
}

/// Build top-to-bottom ordered patch card rows for the Navi tab overview (`S-175`):
/// `01`, `02`, ... in activation order for list-based games (EXE5/EXE6), or slot names (`0A`, `0B`, ...) for slotted games (EXE4).
fn build_ordered_patch_cards(
    content: &Content,
    held: &[Option<cards::Card>],
    slots: Option<&saito_match::build::Slots>,
    budget: Option<&saito_match::build::Budget>,
    problems: &[Problem],
    mut format_name: impl FnMut(EntryHandle, Option<&str>) -> slint::SharedString,
    mut format_mb: impl FnMut(i32) -> slint::SharedString,
) -> Vec<NaviPatchCard> {
    let mut ordered_cards = Vec::new();
    let mut place = 0usize;
    for (i, slot_card) in held.iter().enumerate() {
        let Some((h, variant)) = slot_card else { continue };
        let order = match slots {
            Some(s) => s.name(i).map(str::to_string).unwrap_or_else(|| format!("{:02}", place + 1)),
            None => format!("{:02}", place + 1),
        };
        let name = format_name(*h, variant.as_deref());
        let megabytes = budget
            .map(|b| {
                let cost = b.cost_of(content, *h) as i32;
                if cost > 0 { format_mb(cost) } else { slint::SharedString::from("—") }
            })
            .unwrap_or_default();
        let card_item = Item { def: h.0, variant: variant.clone() };
        let bad = problems.iter().any(|p| {
            (p.field.as_deref() == Some(facts::PATCH_CARDS) && (p.at(place) || matches!(p.what, Wrong::Budget(_))))
                || matches!(&p.what, Wrong::Mixed { items, .. } if items.contains(&(Registry::Entry, card_item.clone())))
        });
        ordered_cards.push(NaviPatchCard { order: order.into(), name, megabytes, bad });
        place += 1;
    }
    ordered_cards
}

/// Format the patch card budget/slot header badge and whether it exceeds the limit (`S-175`).
fn patch_cards_budget_summary(
    has_patch_cards: bool,
    budget: Option<&saito_match::build::Budget>,
    slotted: bool,
    filled: usize,
    total_slots: usize,
) -> (slint::SharedString, bool) {
    if !has_patch_cards {
        (slint::SharedString::default(), false)
    } else if let Some(b) = budget {
        (format!("{}/{} MB", b.count.used, b.count.limit).into(), b.count.used > b.count.limit)
    } else if slotted {
        (format!("{filled}/{total_slots}").into(), false)
    } else {
        (slint::SharedString::default(), false)
    }
}

/// Adjust the build's base HP by `delta`, clamped to its legal range. Returns whether it changed.
fn step_base_hp(draft: &mut Draft, delta: i32) -> bool {
    let kit = draft.kit.clone();
    let Some((min, max)) = kit.builds.base_hp_range(draft.content(), draft.side()) else { return false };
    let cur = kit.builds.base_hp(draft.content(), draft.side()).unwrap_or(max);
    let next = (cur as i32 + delta).clamp(min as i32, max as i32) as u16;
    if next == cur {
        return false;
    }
    set_base_hp(draft, next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_match::build::{Builds, Checked};
    use saito_match::testing::patch_cards;

    #[test]
    fn ordered_patch_cards_preserve_activation_order_and_budget_in_exe6() {
        let content = saito_match::testing::exe6_content();
        let builds = Builds::of(&content, "exe6").unwrap();
        let mut side = builds.new_build(&content, "falzar").unwrap();
        let stated = patch_cards(&content, "exe6", "kettle,skarab");
        side.set_fact(&content, facts::PATCH_CARDS, &stated).unwrap();

        let mut checked = Checked::of(&content, "exe6", &side);
        let overview = checked.overview(&content, &side).unwrap();
        let budget = overview.budget(facts::PATCH_CARDS);
        let held = cards::held(&builds, &content, &side, facts::PATCH_CARDS);
        let rows = build_ordered_patch_cards(
            &content,
            &held,
            None,
            budget,
            &checked.problems,
            |h, _| content.defs.entry(h).key.clone().into(),
            |mb| format!("{mb} MB").into(),
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].order.as_str(), "01");
        assert!(rows[0].name.as_str().contains("kettle"));
        assert_eq!(rows[1].order.as_str(), "02");
        assert!(rows[1].name.as_str().contains("skarab"));
        assert!(!rows[0].megabytes.is_empty());

        let (summary, over) = patch_cards_budget_summary(true, budget, false, rows.len(), held.len());
        assert!(summary.as_str().ends_with("/80 MB"), "unexpected budget summary: {summary}");
        assert!(!over);
    }

    #[test]
    fn slotted_patch_cards_use_slot_names_in_exe4() {
        let content = saito_match::testing::exe4_content();
        let builds = Builds::of(&content, "exe4").unwrap();
        let side = builds.new_build(&content, "redsun").unwrap();
        let slots = builds.slots.as_ref().filter(|s| s.field == facts::PATCH_CARDS).expect("EXE4 has patch card slots");
        let held = cards::held(&builds, &content, &side, facts::PATCH_CARDS);
        assert!(!held.is_empty());
        let first_card = EntryHandle(
            crate::builds::edit::of_game(&content, "exe4", Registry::Entry, Some("patch_cards"))
                .into_iter()
                .next()
                .expect("EXE4 has patch cards"),
        );
        let mut fake_held = vec![None; held.len()];
        fake_held[0] = Some((first_card, None));
        let rows = build_ordered_patch_cards(
            &content,
            &fake_held,
            Some(slots),
            None,
            &[],
            |h, _| content.defs.entry(h).key.clone().into(),
            |mb| format!("{mb} MB").into(),
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].order.as_str(), slots.name(0).unwrap());
        assert_eq!(rows[0].megabytes.as_str(), "");
        let (summary, over) = patch_cards_budget_summary(true, None, true, rows.len(), fake_held.len());
        assert_eq!(summary.as_str(), format!("1/{}", fake_held.len()));
        assert!(!over);
    }

    #[test]
    fn exe2_style_choice_splits_elemental_2x2_from_normal_hub_1x2() {
        let exe2 = saito_match::testing::exe2_content();
        let builds2 = Builds::of(&exe2, "exe2").unwrap();
        let style2 = builds2.choices.iter().find(|c| c.id == "style_type").unwrap();
        let (cols, split, order, centered) = choice_layout(style2);
        assert_eq!((cols, split, centered), (3, 4, false));
        let displayed_ids: Vec<&str> = order.iter().map(|&i| style2.presets[i].id.as_str()).collect();
        assert_eq!(displayed_ids, ["guts", "custom", "team", "shield", "normal", "hub"]);

        let elem2 = builds2.choices.iter().find(|c| c.id == "style_element").unwrap();
        assert_eq!(choice_layout(elem2), (4, 0, vec![0, 1, 2, 3], false));

        let exe3 = saito_match::testing::exe3_content();
        let builds3 = Builds::of(&exe3, "exe3").unwrap();
        let style3 = builds3.choices.iter().find(|c| c.id == "style_type").unwrap();
        assert_eq!(choice_layout(style3), (4, 0, (0..style3.presets.len()).collect(), false));
    }

    #[test]
    fn oss_character_choice_is_centered_and_star_shield_lives_in_abilities() {
        let oss = saito_match::testing::oss_content();
        let builds = Builds::of(&oss, "oss").unwrap();
        let character = builds.choices.iter().find(|c| c.id == "character").expect("OSS has character choice");
        assert_eq!(choice_layout(character), (0, 0, vec![0, 1], true));

        let mut side = builds.new_build(&oss, "").unwrap();
        builds.take_preset(&oss, &mut side, "character", "star").unwrap();
        let mut checked = Checked::of(&oss, "oss", &side);
        let overview = checked.overview(&oss, &side).expect("OSS Star Force overview");
        assert!(overview.back_special.is_none(), "Star Force Y Shield must live in abilities, not header weapons");
        assert_eq!(
            overview.abilities,
            vec![
                saito_match::build::Source::Named("shield".into()),
                saito_match::build::Source::Named("lock_on".into()),
            ]
        );

        let exe4 = saito_match::testing::exe4_content();
        let builds4 = Builds::of(&exe4, "exe4").unwrap();
        let karma = builds4.choices.iter().find(|c| c.id == "light_dark").expect("EXE4 has light_dark choice");
        assert_eq!(choice_layout(karma), (0, 0, vec![0, 1], false));
    }

    #[test]
    fn other_navi_note_only_shows_in_games_with_navicust_or_patch_cards() {
        let exe45 = saito_match::testing::exe45_content();
        let megaman45 = saito_match::ids::navi(&exe45, "exe45", "megaman").unwrap();
        let protoman45 = saito_match::ids::navi(&exe45, "exe45", "protoman").unwrap();
        assert!(!show_other_navi_note(&exe45, "exe45", megaman45));
        assert!(!show_other_navi_note(&exe45, "exe45", protoman45));

        let exe5 = saito_match::testing::exe5_content();
        let megaman5 = saito_match::ids::navi(&exe5, "exe5", "megaman").unwrap();
        let protoman5 = saito_match::ids::navi(&exe5, "exe5", "protoman").unwrap();
        assert!(!show_other_navi_note(&exe5, "exe5", megaman5));
        assert!(show_other_navi_note(&exe5, "exe5", protoman5));

        let exe6 = saito_match::testing::exe6_content();
        let megaman6 = saito_match::ids::navi(&exe6, "exe6", "megaman").unwrap();
        let heatman6 = saito_match::ids::navi(&exe6, "exe6", "heatman").unwrap();
        assert!(!show_other_navi_note(&exe6, "exe6", megaman6));
        assert!(show_other_navi_note(&exe6, "exe6", heatman6));
    }

    #[test]
    fn exe45_overview_omits_redundant_charge_shot_header() {
        let exe45 = saito_match::testing::exe45_content();
        let builds = Builds::of(&exe45, "exe45").unwrap();
        let mut side = builds.new_build(&exe45, "").unwrap();
        for key in ["megaman", "protoman", "bass"] {
            let navi = saito_match::ids::navi(&exe45, "exe45", key).unwrap();
            builds.set_navi(&exe45, &mut side, navi).unwrap();
            let mut checked = Checked::of(&exe45, "exe45", &side);
            let overview = checked.overview(&exe45, &side).expect("EXE4.5 overview");
            assert!(overview.charge_shot.is_none(), "{key}: R/L action choices already list every navi skill");
            assert!(overview.b_button.is_none());
            assert!(overview.back_special.is_none());
        }
    }

    #[test]
    fn exe45_overview_lists_innate_abilities_and_navi_element() {
        let exe45 = saito_match::testing::exe45_content();
        let builds = Builds::of(&exe45, "exe45").unwrap();
        let mut side = builds.new_build(&exe45, "").unwrap();

        let cases: &[(&str, Element, &[&str])] = &[
            ("megaman", Element::Null, &[]),
            ("roll", Element::Null, &["float_shoes", "first_barrier.barrier/10"]),
            ("gutsman", Element::Null, &["undershirt"]),
            ("windman", Element::Null, &["float_shoes", "air_shoes"]),
            ("fireman", Element::Fire, &[]),
            ("thunderman", Element::Elec, &[]),
            ("metalman", Element::Null, &["super_armor", "float_shoes"]),
            ("junkman", Element::Null, &["super_armor"]),
            ("aquaman", Element::Aqua, &[]),
            ("woodman", Element::Wood, &[]),
            ("knightman", Element::Null, &["super_armor"]),
            ("napalmman", Element::Fire, &[]),
            ("iceman", Element::Aqua, &[]),
            ("elecman", Element::Elec, &["float_shoes"]),
            ("plantman", Element::Wood, &[]),
            ("bass", Element::Null, &["float_shoes", "first_barrier.barrier/100"]),
        ];

        for &(key, expected_elem, expected_abilities) in cases {
            let navi = saito_match::ids::navi(&exe45, "exe45", key).unwrap();
            builds.set_navi(&exe45, &mut side, navi).unwrap();
            let mut checked = Checked::of(&exe45, "exe45", &side);
            assert_eq!(navi_element(&exe45, navi, checked.stats()), expected_elem, "{key} element");
            let overview = checked.overview(&exe45, &side).expect("EXE4.5 overview");
            let expected: Vec<saito_match::build::Source> = expected_abilities.iter().map(|&k| saito_match::build::Source::Named(k.into())).collect();
            assert_eq!(overview.abilities, expected, "{key} innate abilities");
            for &ability in expected_abilities {
                assert!(
                    exe45.strings.text(saito_match::build::ABILITIES_TABLE, ability).is_some(),
                    "missing EXE4.5 ability localization for {ability}"
                );
            }
        }

        // Non-form-changing elemental navis in EXE6 also show their own element.
        let exe6 = saito_match::testing::exe6_content();
        let builds6 = Builds::of(&exe6, "exe6").unwrap();
        let mut side6 = builds6.new_build(&exe6, "gregar").unwrap();
        let heatman6 = saito_match::ids::navi(&exe6, "exe6", "heatman").unwrap();
        builds6.set_navi(&exe6, &mut side6, heatman6).unwrap();
        let checked6 = Checked::of(&exe6, "exe6", &side6);
        assert_eq!(navi_element(&exe6, heatman6, checked6.stats()), Element::Fire);

        // Form-changing MegaMan still reflects Style / Armor / Patch Card body element.
        let exe3 = saito_match::testing::exe3_content();
        let builds3 = Builds::of(&exe3, "exe3").unwrap();
        let mut side3 = builds3.new_build(&exe3, "white").unwrap();
        builds3.take_preset(&exe3, &mut side3, "style_type", "guts").unwrap();
        builds3.take_preset(&exe3, &mut side3, "style_element", "aqua").unwrap();
        let checked3 = Checked::of(&exe3, "exe3", &side3);
        let megaman3 = side3.navi(&exe3);
        assert_eq!(navi_element(&exe3, megaman3, checked3.stats()), Element::Aqua);
    }
}
