//! Static checks the type checker can't make (docs/design/content-model-v2.md
//! §7.7): lints for placeholder asset names, modules under `compat/`, kind
//! keys not qualified by their owner's folder, and table constants passed on
//! without a type.
//!
//! The checks read the source through a small scanner: comments are
//! dropped and string contents masked, so a pattern never matches inside
//! either, and positions are kept.

use crate::Problem;

/// A module's source with comments blanked and string contents masked
/// (quotes kept), byte for byte.
pub struct Scanned<'a> {
    pub source: &'a str,
    pub code: String,
}

impl Scanned<'_> {
    pub fn new(source: &str) -> Scanned<'_> {
        let b = source.as_bytes();
        let mut code = Vec::with_capacity(b.len());
        let mut i = 0;
        // The level of a long bracket at `i` (`[[`, `[=[`...), if one starts
        // there.
        let long_open = |i: usize| -> Option<usize> {
            if b.get(i) != Some(&b'[') {
                return None;
            }
            let mut j = i + 1;
            while b.get(j) == Some(&b'=') {
                j += 1;
            }
            (b.get(j) == Some(&b'[')).then_some(j - i - 1)
        };
        let long_close = |from: usize, level: usize| -> usize {
            let close: Vec<u8> = std::iter::once(b']').chain(std::iter::repeat_n(b'=', level)).chain([b']']).collect();
            b[from..].windows(close.len()).position(|w| w == close).map_or(b.len(), |p| from + p + close.len())
        };
        let blank = |code: &mut Vec<u8>, from: usize, to: usize, keep_ends: bool| {
            for (k, &c) in b[from..to].iter().enumerate() {
                let end = keep_ends && (k == 0 || from + k == to - 1);
                code.push(if c == b'\n' { b'\n' } else if end { c } else { b' ' });
            }
        };
        while i < b.len() {
            if b[i] == b'-' && b.get(i + 1) == Some(&b'-') {
                let end = match long_open(i + 2) {
                    Some(level) => long_close(i + 2, level),
                    None => b[i..].iter().position(|&c| c == b'\n').map_or(b.len(), |p| i + p),
                };
                blank(&mut code, i, end, false);
                i = end;
            } else if b[i] == b'"' || b[i] == b'\'' || b[i] == b'`' {
                let q = b[i];
                let mut j = i + 1;
                while j < b.len() && b[j] != q && b[j] != b'\n' {
                    j += if b[j] == b'\\' { 2 } else { 1 };
                }
                let end = (j + 1).min(b.len());
                blank(&mut code, i, end, true);
                i = end;
            } else if let Some(level) = long_open(i) {
                let end = long_close(i, level);
                blank(&mut code, i, end, true);
                i = end;
            } else {
                code.push(b[i]);
                i += 1;
            }
        }
        Scanned { source, code: String::from_utf8_lossy(&code).into_owned() }
    }

    /// The line (from 1) of byte `at`.
    pub fn line(&self, at: usize) -> usize {
        self.source[..at].bytes().filter(|&c| c == b'\n').count() + 1
    }

    /// Every place `pattern` starts in the code, where it isn't the tail of
    /// a longer name.
    pub fn find<'p>(&'p self, pattern: &'p str) -> impl Iterator<Item = usize> + 'p {
        self.code.match_indices(pattern).map(|(at, _)| at).filter(move |&at| {
            let before = self.code[..at].chars().next_back();
            !(pattern.starts_with(|c: char| c.is_alphanumeric() || c == '_')
                && before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.' || c == ':'))
        })
    }

    /// The string literal starting at byte `at` (at its quote), unescaped
    /// naively.
    pub fn string_at(&self, at: usize) -> Option<&str> {
        let q = self.source[at..].chars().next()?;
        if !matches!(q, '"' | '\'') {
            return None;
        }
        let rest = &self.source[at + 1..];
        rest.find(q).map(|end| &rest[..end])
    }
}

/// The owner whose folder module `path` is in, if it is in one: a chip's
/// (`chips/<chip>/`), a navi's (`navis/<navi>/`), or, in a navi's folder,
/// a form's (`navis/<navi>/forms/<form>/`).
fn owner(path: &str) -> Option<&str> {
    let (top, rest) =
        ["chips/", "navis/", "forms/", "weapons/", "stages/"].iter().find_map(|top| Some((*top, path.strip_prefix(top)?)))?;
    let mut parts = rest.split('/');
    let first = parts.next()?;
    let inside: Vec<&str> = parts.collect();
    // A module right under the top folder has no owner.
    let _file = inside.last()?;
    if top != "navis/" {
        return Some(first);
    }
    if let ["forms", form, _, ..] = inside[..] {
        return Some(form);
    }
    Some(first)
}

/// Module-level table constants (`local SPEC = { ... }`) that are passed to
/// a function without a type annotation: (the constant's line, its name,
/// the line it is passed on).
///
/// The checker can't check such a table's shape. A table literal bound
/// without an annotation is unsealed, so it passes for any table type whose
/// required fields it has: a misspelled optional field isn't an error. And
/// a function of another module is `any` to the checker (it checks each
/// module on its own), so nothing at all is checked there. With the
/// annotation (`local SPEC: HeatFlame = { ... }`, the type one of the
/// pack's shared types in `types.d.luau`), the literal is checked where it
/// is written.
pub fn untyped_constants(s: &Scanned) -> Vec<(usize, String, usize)> {
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    let code = s.code.as_str();
    let mut out = Vec::new();
    let mut at = 0;
    for line in code.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let Some(rest) = line.strip_prefix("local ") else { continue };
        let name: &str = &rest[..rest.find(|c: char| !ident(c)).unwrap_or(rest.len())];
        // `local NAME = {`: one name, no annotation, a table literal.
        let after = rest[name.len()..].trim_start();
        if name.is_empty() || !after.strip_prefix('=').is_some_and(|v| v.trim_start().starts_with('{')) {
            continue;
        }
        let declared = start + "local ".len();
        let passed = s.find(name).find(|&u| {
            let (before, following) = (code[..u].trim_end(), code[u + name.len()..].trim_start());
            if u == declared || code[u + name.len()..].starts_with(ident) {
                return false;
            }
            // An argument by itself: between `(` or `,` and `,` or `)`.
            if !before.ends_with(['(', ',']) || !following.starts_with([')', ',']) {
                return false;
            }
            // Of a call: the innermost bracket open here is a `(` after a
            // name or a closing bracket, and not a function definition's.
            let mut depth = 0;
            let open = code[..u].char_indices().rev().find(|&(_, c)| match c {
                ')' | '}' | ']' => {
                    depth += 1;
                    false
                }
                '(' | '{' | '[' if depth > 0 => {
                    depth -= 1;
                    false
                }
                '(' | '{' | '[' => true,
                _ => false,
            });
            let Some((open, '(')) = open else { return false };
            let callee = code[..open].trim_end();
            if !callee.ends_with(|c: char| ident(c) || c == ')' || c == ']') {
                return false;
            }
            let head = &code[code[..open].rfind('\n').map_or(0, |n| n + 1)..open];
            !head.rfind("function").is_some_and(|f| !head[f..].contains('('))
        });
        if let Some(u) = passed {
            out.push((s.line(declared), name.to_string(), s.line(u)));
        }
    }
    out
}

/// What of the playing game's context module source `source` reaches for
/// by itself, each with its line (docs/design/content-model-v2.md §4.0): a
/// support pack's module has no `asset` and no `rules` (its environment
/// lacks them, so the use fails when it runs; a local of the name, a
/// sword's rules, is its own) and writes no id of its own
/// (`id = "..."`: an id names the game's definition, so it comes from the
/// game's caller).
pub fn game_context(source: &str) -> Vec<(usize, String)> {
    let s = Scanned::new(source);
    let mut out = Vec::new();
    for at in s.find("asset") {
        let after = s.code[at + "asset".len()..].trim_start();
        if after.starts_with(['.', '[', ':']) {
            out.push((s.line(at), "`asset` (the game's: a support pack's environment has none)".to_string()));
        }
    }
    for at in s.find("rules") {
        let after = s.code[at + "rules".len()..].trim_start();
        if ["state", "setup", "side", "state_of", "setup_of"].iter().any(|f| after.strip_prefix('.').is_some_and(|a| a.starts_with(f))) {
            out.push((s.line(at), "`rules` (the game's: a support pack's environment has none)".to_string()));
        }
    }
    for at in s.find("id") {
        let after = &s.code[at + 2..];
        let Some(value) = after.trim_start().strip_prefix('=') else { continue };
        if value.starts_with('=') {
            continue;
        }
        let quote = at + 2 + (after.len() - value.len()) + (value.len() - value.trim_start().len());
        if let Some(id) = s.string_at(quote) {
            out.push((s.line(at), format!("`id = {id:?}` (an id names the game's definition: the game's caller passes it)")));
        }
    }
    out.sort();
    out
}

/// The files a recipe module's literal `data("...")` calls read, each with
/// its line (docs/design/extraction-recipes.md §4.5: what a recipe reads is
/// a file of its game's `compat/`).
pub fn data_reads(source: &str) -> Vec<(usize, String)> {
    let s = Scanned::new(source);
    let mut out = Vec::new();
    for at in s.find("data") {
        let after = s.code[at + "data".len()..].trim_start();
        let Some(arg) = after.strip_prefix('(') else { continue };
        let quote = s.code.len() - arg.trim_start().len();
        if let Some(path) = s.string_at(quote) {
            out.push((s.line(at), path.to_string()));
        }
    }
    out
}

/// The lints for module `path` (relative to the pack root, with `.luau`).
pub fn lints(path: &str, source: &str) -> Vec<Problem> {
    let mut out = Vec::new();
    if path.starts_with("compat/") {
        out.push(format!("{path}: compat holds the original's numbers as TOML; no module lives under compat/"));
    }
    let s = Scanned::new(source);
    // Placeholder asset names (`sprite-0c-01`): name the asset first.
    for kind in ["sprite", "sound", "banner", "background", "mugshot"] {
        let call = format!("asset.{kind}(");
        for at in s.find(&call) {
            let arg = at + call.len();
            let name = s.source[arg..].trim_start();
            let quote = arg + (s.source[arg..].len() - name.len());
            if let Some(name) = s.string_at(quote)
                && name.strip_prefix(kind).and_then(|r| r.strip_prefix('-')).is_some_and(|r| {
                    !r.is_empty() && r.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
                })
            {
                out.push(format!(
                    "{path}:{}: {name:?} is a placeholder; name the asset in compat/assets.toml first",
                    s.line(at)
                ));
            }
        }
    }
    for (line, name, passed) in untyped_constants(&s) {
        out.push(format!(
            "{path}:{line}: the table constant `{name}` is passed on (line {passed}) without a type: \
             annotate it (`local {name}: <its type> = {{ ... }}`) so the checker checks its shape"
        ));
    }
    // The rules' state is theirs (docs/design/rules-in-luau.md §4.5): only
    // a game's rules (modules under rules/) reach it.
    if !path.starts_with("rules/") {
        for call in ["rules.state(", "rules.setup(", "rules.side(", "rules.state_of(", "rules.setup_of("] {
            for at in s.find(call) {
                out.push(format!(
                    "{path}:{}: `{}` is the rules' own: only modules under rules/ call it; content reaches a game's rules \
                     through its API module",
                    s.line(at),
                    &call[..call.len() - 1]
                ));
            }
        }
    }
    // A kind in an owner's folder is keyed under its owner.
    if let Some(owner) = owner(path) {
        for at in s.find("new.kind") {
            let rest = &s.code[at..];
            let Some(id) = rest.find("id").filter(|&i| i < rest.find('}').unwrap_or(rest.len())) else { continue };
            let after = &s.code[at + id + 2..];
            let Some(eq) = after.find('=') else { continue };
            let quote = at + id + 2 + eq + 1 + (after[eq + 1..].len() - after[eq + 1..].trim_start().len());
            if let Some(key) = s.string_at(quote) {
                let local = key.split_once(':').map_or(key, |(_, k)| k);
                // Chip folders keep their content names; other owners use
                // snake_case folders while their IDs keep their spelling.
                let matches = local.split_once('/').is_some_and(|(name, _)| {
                    name == owner || (!path.starts_with("chips/") && name.replace('-', "_") == owner)
                });
                if !matches {
                    out.push(format!("{path}:{}: kind {key:?} lives in {owner}'s folder: key it \"{owner}/...\"", s.line(at)));
                }
            }
        }
    }
    out
}

/// Default cap on top-level `local` declarations per Luau module (Luau's VM
/// hard limit is 200 locals per chunk/function).
pub const DEFAULT_MAX_TOP_LOCALS: usize = 80;

/// Default cap on lines per non-data Luau module.
pub const DEFAULT_MAX_LINES: usize = 800;

/// Ratchet caps for existing modules that exceed [`DEFAULT_MAX_TOP_LOCALS`].
/// Values may only be tightened (or entries removed) as mega-files are split.
const TOP_LOCAL_RATCHET: &[(&str, usize)] = &[
    ("exe2/chips/bomb/init.luau", 95),
    ("exe2/chips/field/init.luau", 151),
    ("exe2/chips/pa/init.luau", 94),
    ("exe2/chips/ranged/init.luau", 92),
    ("exe2/chips/support/init.luau", 131),
    ("exe3/chips/pa/init.luau", 101),
    ("exe3/chips/trap/init.luau", 116),
    ("exe3/chips/utility/init.luau", 117),
    ("exe4/rules/auto_battle/place.luau", 108),
    ("exe5/rules/auto_battle/place.luau", 83),
    ("exe6/chips/mstrcros/navi.luau", 114),
];

/// Ratchet caps for existing modules that exceed [`DEFAULT_MAX_LINES`].
/// Values may only be tightened (or entries removed) as mega-files are split.
const LINE_COUNT_RATCHET: &[(&str, usize)] = &[
    ("exe2/chips/bomb/init.luau", 1641),
    ("exe2/chips/field/init.luau", 3714),
    ("exe2/chips/navis/helpers.luau", 858),
    ("exe2/chips/navis/part1.luau", 1876),
    ("exe2/chips/navis/part2.luau", 2193),
    ("exe2/chips/pa/init.luau", 3995),
    ("exe2/chips/punch/init.luau", 815),
    ("exe2/chips/ranged/init.luau", 1796),
    ("exe2/chips/support/init.luau", 2600),
    ("exe3/chips/elec/init.luau", 916),
    ("exe3/chips/giga/init.luau", 1832),
    ("exe3/chips/magnum/init.luau", 1211),
    ("exe3/chips/mega/init.luau", 2283),
    ("exe3/chips/navis/helpers.luau", 1775),
    ("exe3/chips/navis/part1.luau", 1778),
    ("exe3/chips/navis/part2.luau", 3212),
    ("exe3/chips/pa/init.luau", 3033),
    ("exe3/chips/punch/init.luau", 895),
    ("exe3/chips/trap/init.luau", 2100),
    ("exe3/chips/utility/init.luau", 3050),
    ("exe3/chips/utility/viruses.luau", 1123),
    ("exe3/navicust/abilities.luau", 1050),
    ("exe3/navis/megaman/weapons/charged_shot.luau", 1046),
    ("exe3/stages.luau", 1682),
    ("exe4/rules/auto_battle/place.luau", 1085),
    ("exe4/stages.luau", 1341),
    ("exe5/rules/auto_battle/place.luau", 878),
    ("exe5/stages.luau", 1368),
    ("exe6/chips/mstrcros/navi.luau", 862),
    ("exe6/stages.luau", 2743),
];

/// Count top-level `local` declarations in `source` (comments and string
/// contents excluded).
pub fn top_level_locals(source: &str) -> usize {
    Scanned::new(source).code.lines().filter(|l| l.starts_with("local ")).count()
}

/// Architectural fitness function guarding module size and Luau top-level
/// local register pressure (`full` is `<pack>/<path>`).
pub fn size_ratchet(full: &str, source: &str) -> Vec<Problem> {
    let mut out = Vec::new();
    let locals = top_level_locals(source);
    let local_cap = TOP_LOCAL_RATCHET.iter().find(|(p, _)| *p == full).map_or(DEFAULT_MAX_TOP_LOCALS, |(_, cap)| *cap);
    if locals > local_cap {
        out.push(format!(
            "{full}: {locals} top-level `local` declarations exceed cap {local_cap} (Luau VM limit is 200); split this module"
        ));
    }
    let lines = source.lines().count();
    let line_cap = LINE_COUNT_RATCHET.iter().find(|(p, _)| *p == full).map_or(DEFAULT_MAX_LINES, |(_, cap)| *cap);
    if lines > line_cap {
        out.push(format!("{full}: {lines} lines exceed cap {line_cap}; split this module instead of growing it further"));
    }
    if full != "exelib/panels.luau" {
        let s = Scanned::new(source);
        for raw in ["0x3F880080", "0x3F88_0080"] {
            for at in s.find(raw) {
                out.push(format!(
                    "{full}:{}: raw panel occupancy bitmask `{raw}` must use `panels.OCCUPIED` from `@exelib/panels`",
                    s.line(at)
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recipes_data_reads_are_found() {
        let src = "local assets = data(\"compat/assets.toml\")\n-- data(\"compat/x.toml\")\nlocal t = metadata(\"no\")\nlocal c = data( 'compat/chips.toml' )\n";
        assert_eq!(data_reads(src), [(1, "compat/assets.toml".to_string()), (4, "compat/chips.toml".to_string())]);
    }

    #[test]
    fn comments_and_strings_are_not_code() {
        let s = Scanned::new("local x = 'me:set_action(1)' -- me:set_action(2)\n--[[ me:set_action(3) ]] me:set_action(4)\n");
        assert_eq!(s.find(":set_action(").count(), 1);
        assert_eq!(s.code.len(), s.source.len());
    }

    #[test]
    fn a_table_constant_passed_on_needs_its_type() {
        let flagged = |src: &str| -> Vec<String> { untyped_constants(&Scanned::new(src)).into_iter().map(|(_, n, _)| n).collect() };
        // Passed to a function (another module's is `any` to the checker; a
        // typed one of this module takes an unsealed table as it comes).
        assert_eq!(flagged("local FLAME = { ticks = 30 }\nflame.spawn(me, x, y, FLAME, damage)\n"), ["FLAME"]);
        assert_eq!(flagged("local PHASES = { [0] = a, [4] = b }\nlocal function f(me)\n    run(me, PHASES)\nend\n"), ["PHASES"]);
        assert_eq!(flagged("local A = {\n    1,\n    2,\n}\npick(A)\n"), ["A"]);
        // Annotated, it is checked where it is written.
        assert!(flagged("local FLAME: HeatFlame = { ticks = 30 }\nflame.spawn(me, x, y, FLAME, damage)\n").is_empty());
        // Not passed on: indexed, iterated, a field of another table, a
        // definition's argument inline, a parameter of the same name.
        for src in [
            "local T = { 1, 2 }\nlocal x = T[1]\n",
            "local T = { 1, 2 }\nfor _, v in T do print(v) end\n",
            "local T = { 1, 2 }\nlocal U = { T, 3 }\n",
            "local T = { 1, 2 }\nlocal x = f(T[1], T.n)\n",
            "local K = new.kind { id = 'k' }\nbattle.spawn(K, pos)\n",
            "local T = { 1 }\nlocal function f(a, T)\nend\n",
            "local t = 3\nf(t)\n",
            "    local T = { 1 }\n    f(T)\n",
        ] {
            assert!(flagged(src).is_empty(), "{src}");
        }
        let l = lints("lib/x.luau", "local FLAME = { ticks = 30 }\nflame.spawn(FLAME)\n");
        assert!(l.len() == 1 && l[0].starts_with("lib/x.luau:1: the table constant `FLAME`"), "{l:?}");
    }

    #[test]
    fn lints_catch_placeholders_compat_modules_and_unqualified_kinds() {
        let l = lints("chips/minibomb/init.luau", "local S = asset.sprite('sprite-0c-01')\nlocal K = new.kind { id = 'bomb', pool = 'attack' }\n");
        assert_eq!(l.len(), 2, "{l:?}");
        assert!(l[0].contains("placeholder") && l[1].contains("minibomb/"));
        assert!(lints("chips/minibomb/init.luau", "local K = new.kind { id = 'minibomb/held', pool = 'effect' }").is_empty());
        assert!(lints("lib/bombs/bomb.luau", "local K = new.kind { id = 'bomb', pool = 'attack' }").is_empty());
        // A navi's folder (without its index prefix), and a form's inside it.
        let dash = "local K = new.kind { id = 'megaman/dash-hit', pool = 'attack' }";
        assert!(lints("navis/megaman/dash_hit.luau", dash).is_empty());
        assert!(lints("navis/megaman/dash_hit.luau", dash).is_empty());
        let wave = "local K = new.kind { id = 'slashcross/sword-wave', pool = 'attack' }";
        assert!(lints("navis/megaman/forms/slashcross/sword_wave.luau", wave).is_empty());
        assert_eq!(lints("navis/megaman/forms/heatcross/sword_wave.luau", wave).len(), 1);
        assert_eq!(lints("navis/megaman/sword_wave.luau", wave).len(), 1);
        assert_eq!(lints("compat/x.luau", "").len(), 1);
        // The rules. state, outside the rules.
        let l = lints("chips/x/chip.luau", "local s = rules.state()\n");
        assert!(l.len() == 1 && l[0].contains("`rules.state` is the rules' own"), "{l:?}");
        assert!(lints("rules/beast/init.luau", "local s = rules.state()\nlocal u = rules.setup()\n").is_empty());
        // A form's kinds keep the form's ID in a snake_case folder.
        let surge = "local K = new.kind { id = 'spoutcross-beast/surge', pool = 'attack' }";
        assert!(lints("navis/megaman/forms/spoutcross_beast/surge.luau", surge).is_empty());
        assert_eq!(lints("navis/megaman/forms/tengucross_beast/surge.luau", surge).len(), 1);
        let burst = "local K = new.kind { id = 'h-burst/burst', pool = 'attack' }";
        assert!(lints("chips/h-burst/burst.luau", burst).is_empty());
        assert_eq!(lints("chips/h_burst/burst.luau", burst).len(), 1);
        let shared = "local K = new.kind { id = 'megaman/dash-hit', pool = 'attack' }";
        assert!(lints("navis/megaman/dash_hit.luau", shared).is_empty());
        assert!(lints("navis/megaman/dash_hit.luau", shared).is_empty());
        assert_eq!(lints("navis/heatman/dash_hit.luau", shared).len(), 1);
    }

    #[test]
    fn size_ratchet_blocks_unlisted_growth_and_respects_baselines() {
        let ok_src = (0..DEFAULT_MAX_TOP_LOCALS).map(|i| format!("local v{i} = {i}\n")).collect::<String>();
        assert!(size_ratchet("exe3/chips/new_chip/init.luau", &ok_src).is_empty());

        let too_many_locals = (0..=DEFAULT_MAX_TOP_LOCALS).map(|i| format!("local v{i} = {i}\n")).collect::<String>();
        let errs = size_ratchet("exe3/chips/new_chip/init.luau", &too_many_locals);
        assert_eq!(errs.len(), 1, "{errs:?}");
        assert!(errs[0].contains("top-level `local`"));

        // Comments containing `local ` are ignored.
        let commented = format!("{ok_src}-- local fake = 1\n");
        assert!(size_ratchet("exe3/chips/new_chip/init.luau", &commented).is_empty());

        let too_long = "return {}\n".repeat(DEFAULT_MAX_LINES + 1);
        let errs = size_ratchet("exe2/chips/new_chip/init.luau", &too_long);
        assert_eq!(errs.len(), 1, "{errs:?}");
        assert!(errs[0].contains("lines exceed cap"));

        // An existing ratcheted file passes at its cap and fails above it.
        let at_cap = (0..95).map(|i| format!("local v{i} = {i}\n")).collect::<String>();
        assert!(size_ratchet("exe2/chips/bomb/init.luau", &at_cap).is_empty());
        let over_cap = (0..96).map(|i| format!("local v{i} = {i}\n")).collect::<String>();
        assert_eq!(size_ratchet("exe2/chips/bomb/init.luau", &over_cap).len(), 1);

        // Raw panel occupancy bitmask is rejected outside exelib/panels.luau.
        let raw_mask = "local x = field.check(1, 1, 0x10, 0x3F880080)\n";
        assert_eq!(size_ratchet("exe3/chips/foo/init.luau", raw_mask).len(), 1);
        assert!(size_ratchet("exelib/panels.luau", raw_mask).is_empty());
    }
}
