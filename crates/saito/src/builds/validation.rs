//! One cache per loaded game. Match the resolved side (including the active
//! ABD profile) and actual rules, never just a filename or ruleset title.
use super::{
    Kit,
    shelf::Under,
    store::{self, Build},
};
use saito_battle::Content;
use saito_match::{Side, build::Checked, check::Problem, ruleset::Ruleset};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};

const MAX_ROWS: usize = 256;
const MAX_TEXT: usize = 64 * 1024;

struct Prepared {
    text: String,
    build: Build,
    row: Option<Row>,
}

#[derive(Default)]
enum Warmup {
    #[default]
    Waiting,
    Reading(Receiver<Prepared>),
    Done,
}

#[derive(Default)]
pub(super) struct Validation {
    // Keep only a few full battle states for selecting and editing recent rows.
    recent: VecDeque<(Side, Box<Checked>)>,
    rows: HashMap<Side, Row>,
    parsed: HashMap<String, Build>,
    warmup: Warmup,
}

struct Row {
    base: Vec<Problem>,
    limited: Option<(Ruleset, Vec<Problem>)>,
}

impl Validation {
    fn base(&mut self, content: &Arc<Content>, game: &str, side: &Side) -> &mut Checked {
        if let Some(at) = self.recent.iter().position(|(s, _)| s == side) {
            if at != 0 {
                let hit = self.recent.remove(at).unwrap();
                self.recent.push_front(hit);
            }
        } else {
            self.recent.truncate(3);
            self.recent.push_front((side.clone(), Box::new(Checked::of(content, game, side))));
        }
        &mut self.recent.front_mut().unwrap().1
    }

    pub(super) fn problems(&mut self, content: &Arc<Content>, game: &str, side: &Side, under: Option<Under>) -> Vec<Problem> {
        if !self.rows.contains_key(side) {
            if self.rows.len() >= MAX_ROWS {
                let key = self.rows.keys().next().unwrap().clone();
                self.rows.remove(&key);
            }
            let base = self.base(content, game, side).problems.clone();
            self.rows.insert(side.clone(), Row { base, limited: None });
        }
        let row = &self.rows[side];
        let Some(u) = under else { return row.base.clone() };
        if u.ruleset.limits.is_empty() {
            let mut problems = row.base.clone();
            problems.extend(u.ruleset.problems(u.rulesets, content, side));
            return problems;
        }
        if let Some((rules, problems)) = &row.limited
            && rules == u.ruleset
        {
            return problems.clone();
        }
        let checked = self.base(content, game, side).clone().with_ruleset(content, side, u.rulesets, u.ruleset);
        self.rows.get_mut(side).unwrap().limited = Some((u.ruleset.clone(), checked.problems.clone()));
        checked.problems
    }
}

impl Kit {
    // Only immutable inputs cross threads. Keep the UI's Slint images and
    // checked battles local to this game, and never wait for speculative work.
    pub fn warm_step(&self) {
        let mut cache = self.validation.borrow_mut();
        let next = match &cache.warmup {
            Warmup::Waiting => {
                let (tx, rx) = mpsc::channel();
                let game = self.game.clone();
                let content = self.content().clone();
                let rulesets = self.rulesets();
                let _ = saito_threads::spawn("reading builds", move || {
                    let files = store::list(&game);
                    // A second thread-local rules runtime costs more than
                    // spreading a handful of checks over idle menu frames.
                    let large = files.len() > 8;
                    let mut work = Validation::default();
                    for file in files.into_iter().take(MAX_ROWS) {
                        if file.text.len() > MAX_TEXT {
                            continue;
                        }
                        let Ok(build) = store::read(&content, &game, &file.text) else { continue };
                        let row = if large {
                            let under = rulesets.as_ref().map(|rulesets| {
                                let ruleset = rulesets
                                    .presets
                                    .iter()
                                    .find(|p| Some(&p.name) == build.ruleset.as_ref())
                                    .unwrap_or_else(|| rulesets.first());
                                Under { rulesets, ruleset }
                            });
                            work.problems(&content, &game, &build.side, under);
                            work.rows.remove(&build.side)
                        } else {
                            None
                        };
                        if tx.send(Prepared { text: file.text, build, row }).is_err() {
                            break;
                        }
                    }
                });
                cache.warmup = Warmup::Reading(rx);
                return;
            }
            Warmup::Reading(rx) => rx.try_recv(),
            Warmup::Done => return,
        };
        match next {
            Ok(Prepared { text, build, row }) => {
                if let Some(row) = row {
                    if cache.rows.len() < MAX_ROWS {
                        cache.rows.entry(build.side.clone()).or_insert(row);
                    }
                } else {
                    cache.problems(self.content(), &self.game, &build.side, None);
                }
                self.pictures.navi(build.side.navi(self.content()));
                if cache.parsed.len() < MAX_ROWS {
                    cache.parsed.insert(text, build);
                }
            }
            Err(TryRecvError::Disconnected) => cache.warmup = Warmup::Done,
            Err(TryRecvError::Empty) => {}
        }
    }

    /// Always match the current file bytes, including after an external edit.
    pub(super) fn parse_build(&self, text: &str) -> Result<Build, String> {
        let mut cache = self.validation.borrow_mut();
        if let Some(build) = cache.parsed.get(text) {
            return Ok(build.clone());
        }
        let build = store::read(self.content(), &self.game, text)?;
        if cache.parsed.len() < MAX_ROWS && text.len() <= MAX_TEXT {
            cache.parsed.insert(text.to_owned(), build.clone());
        }
        Ok(build)
    }

    pub fn checked(&self, side: &Side) -> Checked {
        self.with_checked(side, |c| c.clone())
    }

    pub(super) fn with_checked<T>(&self, side: &Side, f: impl FnOnce(&mut Checked) -> T) -> T {
        f(self.validation.borrow_mut().base(self.content(), &self.game, side))
    }

    pub(super) fn problems(&self, side: &Side, under: Option<Under>) -> Vec<Problem> {
        self.validation.borrow_mut().problems(self.content(), &self.game, side, under)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_match::{
        build::Builds,
        ruleset::{Name, Rulesets},
    };

    #[test]
    fn changing_side_or_limits_invalidates_warm_rows() {
        let content = saito_match::testing::exe6_content();
        let builds = Builds::of(&content, "exe6").unwrap();
        let sides = ["gregar", "falzar"].map(|id| builds.new_build(&content, id).unwrap());
        let rulesets = Rulesets::of(&content, "exe6").unwrap();
        let mut ruleset = Ruleset::open(Name::Own("Test".into()));
        let mut cache = Validation::default();
        for limit in [0, 5, 0] {
            ruleset.limits.mega_total = Some(limit);
            for side in &sides {
                let expected = Checked::under(&content, "exe6", side, &rulesets, &ruleset).problems;
                for _ in 0..2 {
                    assert_eq!(cache.problems(&content, "exe6", side, Some(Under { rulesets: &rulesets, ruleset: &ruleset })), expected);
                }
                assert_eq!(cache.problems(&content, "exe6", side, None), Checked::of(&content, "exe6", side).problems);
            }
        }
        assert_eq!(cache.rows.len(), 2);
    }
}

#[cfg(test)]
#[test]
#[ignore = "local timings, run with --ignored --nocapture"]
fn measure_shelf_checks() {
    use std::{hint::black_box, time::Instant};
    let content = saito_match::testing::exe6_content();
    let builds = saito_match::build::Builds::of(&content, "exe6").unwrap();
    let rulesets = saito_match::ruleset::Rulesets::of(&content, "exe6").unwrap();
    let mut ruleset = rulesets.first().clone();
    ruleset.limits.patch_card_mb = Some(100);
    let under = Some(Under { rulesets: &rulesets, ruleset: &ruleset });
    let side = builds.new_build(&content, "gregar").unwrap();
    let mut cache = Validation::default();
    let mut sides = Vec::new();
    for i in 0..20 {
        let mut s = side.clone();
        let mut folder = s.folder(&content);
        folder.chips.rotate_left(i);
        s.set_folder(&content, &folder).unwrap();
        sides.push(s);
    }
    let _ = Checked::of(&content, "exe6", &side);
    for pass in ["original", "cold", "warm"] {
        let start = Instant::now();
        for s in &sides {
            if pass == "original" {
                black_box(Checked::of(&content, "exe6", s).problems);
                black_box(Checked::under(&content, "exe6", s, &rulesets, &ruleset).problems);
            } else {
                black_box(cache.problems(&content, "exe6", s, None));
                black_box(cache.problems(&content, "exe6", s, under));
            }
        }
        eprintln!("{pass} 20 rows {:?}", start.elapsed());
    }
    eprintln!("{} distinct builds", cache.rows.len());
    for pass in ["original", "warm"] {
        let start = Instant::now();
        for _ in 0..20 {
            let mut c;
            let checked = if pass == "original" {
                c = Checked::of(&content, "exe6", &side);
                &mut c
            } else {
                cache.base(&content, "exe6", &side)
            };
            black_box(checked.overview(&content, &side));
            black_box(checked.face());
        }
        eprintln!("{pass} 20 previews {:?}", start.elapsed());
    }
}
