//! Lobby settings on the wire and the exact bytes used for agreement hashes.
use super::Settings;
use saito_battle::content::Content;
use saito_match::{BackgroundPick, RoundSettings};
use saito_match::ruleset::{Name as RulesetName, Ruleset, Rulesets};
use saito_netplay::wire::{Reader, Writer};
use sha2::{Digest, Sha256};

/// A part of a round as the lobby names it: its name, or none (from the
/// seed).
fn put_name(w: &mut Writer, name: Option<&str>) {
    w.put(&name.unwrap_or("").to_string());
}

impl Settings {
    /// The settings as the lobby carries them: the game; whether setups are
    /// open; the custom screen's time limit (seconds, 0 for none); the ruleset (not its name, which stays with the player: one
    /// version per build; then each category it holds anything back of, by its fact's name, with the names of what it
    /// doesn't allow; then each category it holds anything back of per record, by its fact's name, with each key's
    /// name and the names of what it doesn't allow for that key's records); whether a background left to the seed is
    /// the pool's;
    /// the round wins the set is first to (`n`, a byte), then each of its
    /// `2n − 1` rounds' stage and background by name (empty: from the seed;
    /// another game's background with its game, `exe4:acdc-area`).
    pub fn to_bytes(&self, content: &Content) -> Vec<u8> {
        let mut out = Vec::new();
        let mut w = Writer(&mut out);
        w.put(&self.game);
        w.put(&self.open_setups);
        w.put(&self.custom_screen_time.unwrap_or(0));
        w.put(&self.ruleset.one_per_build);
        let banned = self.ruleset.banned_names(content);
        w.uvarint(banned.len() as u64);
        for (fact, names) in &banned {
            w.put(fact);
            w.uvarint(names.len() as u64);
            for n in names {
                w.put(n);
            }
        }
        let banned_by = self.ruleset.banned_by_names(content);
        w.uvarint(banned_by.len() as u64);
        for (fact, keys) in &banned_by {
            w.put(fact);
            w.uvarint(keys.len() as u64);
            for (key, names) in keys {
                w.put(key);
                w.uvarint(names.len() as u64);
                for n in names {
                    w.put(n);
                }
            }
        }
        w.put(&(self.backgrounds as u8));
        w.put(&self.first_to());
        for r in &self.rounds {
            put_name(&mut w, r.stage.map(|s| saito_match::ids::local(&content.defs.stage(s).key)));
            put_name(&mut w, r.background.as_deref());
        }
        if let Some(rank) = self.random_battle {
            w.put(&rank.as_u8());
        }
        if self.abd_mode != saito_match::AbdMode::Original {
            w.put(&(0x10 | self.abd_mode.as_u8()));
        }
        if let Some(cap) = self.abd_chip_cap
            && saito_match::abd_mode::chip_cap_allowed(&self.game, Some(cap))
        {
            w.put(&(0x50 | (cap & 0x0F)));
        }
        if !self.cs_prob_fix.is_empty() {
            w.put(&0x20u8);
            w.put(&self.cs_prob_fix.bits());
        }
        let caps = saito_match::capabilities::for_game(&self.game);
        if self.all_guard_disabled && caps.all_guard_toggle {
            w.put(&0x40u8);
        }
        if self.dark_cut_in_fix && caps.dark_cut_in_fix {
            w.put(&0x41u8);
        }
        if self.elcpuls2_lc && caps.elcpuls2_lc_toggle {
            w.put(&0x62u8);
        }
        if self.cut_in_enabled && caps.cut_in_toggle && !caps.legacy_cut_in {
            w.put(&0x4Bu8);
        } else if caps.legacy_cut_in && !self.cut_in_enabled {
            // Explicit off so older clients reject a rule they cannot simulate.
            w.put(&0x60u8);
        }
        if self.prism_flash && caps.prism_flash_toggle {
            w.put(&0x4Du8);
        }
        if self.balloon_999 && caps.balloon_999_toggle {
            w.put(&0x4Eu8);
        }
        if self.real_op_auto_charge && caps.real_op_auto_charge_toggle {
            w.put(&0x61u8);
        }
        if !self.sun_enabled && caps.ds_sun_toggle {
            w.put(&0x43u8);
        }
        if self.ds_shout_max_only && caps.ds_shout_toggle {
            w.put(&0x44u8);
        }
        if self.dimming_counter != saito_match::DimmingCounterMode::TimingGuard && caps.dimming_counter_toggle {
            w.put(&0x45u8);
            w.put(&self.dimming_counter.as_u8());
        }
        if self.stage_weight_class != saito_match::StageWeightClass::TriBattle && caps.stage_weight_class {
            w.put(&0x49u8);
            w.put(&self.stage_weight_class.as_u8());
        }
        if self.tournament_intro != saito_battle::setup::TournamentIntroMode::Off {
            w.put(&0x4Au8);
            w.put(&self.tournament_intro.as_u8());
        }
        if self.modern_mode {
            w.put(&0x4Cu8);
        }
        if !self.ruleset.limits.is_empty() {
            w.put(&0x30u8);
            let l = &self.ruleset.limits;
            let mut mask = 0u16;
            let fields: [Option<u32>; 16] = [
                l.standard_copies,
                l.mb_tier_copies[0],
                l.mb_tier_copies[1],
                l.mb_tier_copies[2],
                l.mb_tier_copies[3],
                l.mb_tier_copies[4],
                l.mega_copies,
                l.mega_total,
                l.giga_copies,
                l.giga_total,
                l.patch_card_mb,
                l.star_total,
                l.regular_mb,
                l.tag_mb,
                l.dark_copies,
                l.dark_total,
            ];
            for (bit, val) in fields.iter().enumerate() {
                if val.is_some() {
                    mask |= 1u16 << bit;
                }
            }
            w.put(&mask);
            for val in fields.into_iter().flatten() {
                w.uvarint(val as u64);
            }
        }
        let limits = &self.ruleset.limits;
        if !limits.single_copy.is_empty() || !limits.require_default.is_empty() {
            w.put(&0x4Fu8);
            for names in [&limits.single_copy, &limits.require_default] {
                w.uvarint(names.len() as u64);
                for name in names {
                    w.put(name);
                }
            }
        }
        if self.ruleset.allow_ds {
            w.put(&0x42u8);
        }
        if self.ruleset.foldrbak_once && caps.foldrbak_once_toggle {
            w.put(&0x46u8);
        }
        if self.ruleset.pa_limit != saito_battle::setup::PaLimit::Default && caps.pa_limit_toggle {
            w.put(&0x47u8);
            w.put(&self.ruleset.pa_limit.as_u8());
        }
        let exclusive = self.ruleset.exclusive_names(content);
        if !exclusive.is_empty() {
            w.put(&0x48u8);
            w.uvarint(exclusive.len() as u64);
            for (fact, groups) in &exclusive {
                w.put(fact);
                w.uvarint(groups.len() as u64);
                for group in groups {
                    w.uvarint(group.len() as u64);
                    for n in group {
                        w.put(n);
                    }
                }
            }
        }
        out
    }

    /// Settings from the lobby's bytes, on `content` and its game's
    /// `rulesets`: refused, with why, where their set is first to none or
    /// more than [`saito_match::MAX_FIRST_TO`], they name a stage or a
    /// background the content hasn't, a round a match of the game can't be
    /// fought on, a custom screen time limit a match can't have, a ruleset's
    /// category or item the game hasn't, or a game other than the content's.
    pub fn from_bytes(content: &Content, rulesets: &Rulesets, bytes: &[u8]) -> Result<Settings, String> {
        let bad = |e: std::io::Error| format!("the settings don't decode ({e})");
        let mut r = Reader::new(bytes);
        let game: String = r.get().map_err(bad)?;
        let open_setups: bool = r.get().map_err(bad)?;
        let custom_screen_time = Some(r.get::<u16>().map_err(bad)?).filter(|&s| s != 0);
        if let Some(problem) = saito_match::check_custom_screen_time(custom_screen_time) {
            return Err(problem);
        }
        let one_per_build: bool = r.get().map_err(bad)?;
        let count = r.uvarint().map_err(bad)?;
        let mut banned = Vec::new();
        for _ in 0..count.min(256) {
            let fact: String = r.get().map_err(bad)?;
            let n = r.uvarint().map_err(bad)?;
            let names = (0..n.min(4096)).map(|_| r.get::<String>().map_err(bad)).collect::<Result<Vec<_>, _>>()?;
            banned.push((fact, names));
        }
        let count = r.uvarint().map_err(bad)?;
        let mut banned_by = Vec::new();
        for _ in 0..count.min(256) {
            let fact: String = r.get().map_err(bad)?;
            let keys = r.uvarint().map_err(bad)?;
            let mut of = Vec::new();
            for _ in 0..keys.min(4096) {
                let key: String = r.get().map_err(bad)?;
                let n = r.uvarint().map_err(bad)?;
                let names = (0..n.min(4096)).map(|_| r.get::<String>().map_err(bad)).collect::<Result<Vec<_>, _>>()?;
                of.push((key, names));
            }
            banned_by.push((fact, of));
        }
        let backgrounds = match r.get::<u8>().map_err(bad)? {
            0 => BackgroundPick::Game,
            1 => BackgroundPick::Pool,
            2 => BackgroundPick::GamePool,
            n => return Err(format!("the settings' backgrounds are drawn by an unknown pick ({n})")),
        };
        let first_to: u8 = r.get().map_err(bad)?;
        if first_to == 0 || first_to > saito_match::MAX_FIRST_TO {
            return Err(format!("first to {first_to}: a set is first to 1 to {}", saito_match::MAX_FIRST_TO));
        }
        let count = saito_match::rounds_for(first_to);
        let mut rounds = Vec::with_capacity(count);
        for i in 0..count {
            let stage: String = r.get().map_err(bad)?;
            let background: String = r.get().map_err(bad)?;
            let stage = match stage.as_str() {
                "" => None,
                name => Some(saito_match::ids::stage(content, &game, name).ok_or_else(|| format!("round {}: no stage {name} in {game}", i + 1))?),
            };
            let background = match background.as_str() {
                "" => None,
                name => {
                    let place = if name.contains(':') { "the background pool".to_string() } else { format!("{game}'s pack") };
                    saito_match::background(content, &game, name).ok_or_else(|| format!("round {}: no background {name} in {place}", i + 1))?;
                    Some(name.to_string())
                }
            };
            rounds.push(RoundSettings { stage, background });
        }
        let mut random_battle = None;
        let mut abd_mode = saito_match::AbdMode::Original;
        let mut abd_chip_cap = None;
        let mut cs_prob_fix = saito_match::CsProbFix::NONE;
        let mut all_guard_disabled = false;
        let mut dark_cut_in_fix = false;
        let mut elcpuls2_lc = false;
        let caps = saito_match::capabilities::for_game(&game);
        let mut cut_in_enabled = caps.legacy_cut_in; // Legacy EXE1 rooms always enabled it.
        let mut prism_flash = false;
        let mut balloon_999 = false;
        let mut real_op_auto_charge = false;
        let mut dimming_counter = saito_match::DimmingCounterMode::TimingGuard;
        let mut stage_weight_class = saito_match::StageWeightClass::TriBattle;
        let mut sun_enabled = true;
        let mut ds_shout_max_only = false;
        let mut tournament_intro = saito_battle::setup::TournamentIntroMode::Off;
        let mut modern_mode = false;
        let mut allow_ds = false;
        let mut foldrbak_once = false;
        let mut pa_limit = saito_battle::setup::PaLimit::Default;
        let mut exclusive_names: Vec<(String, Vec<Vec<String>>)> = Vec::new();
        let mut custom_limits = saito_match::ruleset::Limits::default();
        while !r.is_empty() {
            let v: u8 = r.get().map_err(bad)?;
            if v == 0 {
                // legacy explicit None
            } else if v & 0xF0 == 0x10 {
                let mode = saito_match::AbdMode::from_u8(v & 0x0F)
                    .ok_or_else(|| format!("dark soul ai: unknown mode ({})", v & 0x0F))?;
                if !mode.allowed_for(&game) {
                    return Err(format!("dark soul ai mode is not supported for {game}"));
                }
                abd_mode = mode;
            } else if v == 0x20 {
                let bits: u16 = r.get().map_err(bad)?;
                let fix = saito_match::CsProbFix::from_bits(bits);
                if !fix.allowed_for(&game) {
                    return Err(format!("cs prob fix ({bits:#06x}) is not supported for {game}"));
                }
                cs_prob_fix = fix;
            } else if v == 0x30 {
                let mask: u16 = r.get().map_err(bad)?;
                let mut read_opt = |bit: u16| -> Result<Option<u32>, String> {
                    if mask & (1u16 << bit) != 0 {
                        let n = r.uvarint().map_err(bad)?;
                        u32::try_from(n).map(Some).map_err(|_| "limit value overflow".to_string())
                    } else {
                        Ok(None)
                    }
                };
                custom_limits = saito_match::ruleset::Limits {
                    standard_copies: read_opt(0)?,
                    mb_tier_copies: [read_opt(1)?, read_opt(2)?, read_opt(3)?, read_opt(4)?, read_opt(5)?],
                    mega_copies: read_opt(6)?,
                    mega_total: read_opt(7)?,
                    giga_copies: read_opt(8)?,
                    giga_total: read_opt(9)?,
                    patch_card_mb: read_opt(10)?,
                    star_total: read_opt(11)?,
                    regular_mb: read_opt(12)?,
                    tag_mb: read_opt(13)?,
                    dark_copies: read_opt(14)?,
                    dark_total: read_opt(15)?,
                    ..custom_limits
                };
            } else if v == 0x4F {
                for names in [&mut custom_limits.single_copy, &mut custom_limits.require_default] {
                    let n = r.uvarint().map_err(bad)?;
                    if n > saito_match::ruleset::Limits::MAX_NAMES as u64 || !names.is_empty() {
                        return Err("invalid named limits".into());
                    }
                    for _ in 0..n {
                        names.insert(r.get::<String>().map_err(bad)?);
                    }
                }
            } else if v == 0x40 {
                if !saito_match::capabilities::for_game(&game).all_guard_toggle {
                    return Err(format!("all guard option is not supported for {game}"));
                }
                all_guard_disabled = true;
            } else if v == 0x41 {
                if !saito_match::capabilities::for_game(&game).dark_cut_in_fix {
                    return Err(format!("dark cut-in option is not supported for {game}"));
                }
                dark_cut_in_fix = true;
            } else if v == 0x4B {
                if !caps.cut_in_toggle || caps.legacy_cut_in {
                    return Err(format!("cut-in option is not supported for {game}"));
                }
                cut_in_enabled = true;
            } else if v == 0x60 && caps.legacy_cut_in {
                cut_in_enabled = false;
            } else if v == 0x4D {
                if !saito_match::capabilities::for_game(&game).prism_flash_toggle {
                    return Err(format!("prism flash option is not supported for {game}"));
                }
                prism_flash = true;
            } else if v == 0x4E {
                if !saito_match::capabilities::for_game(&game).balloon_999_toggle {
                    return Err(format!("balloon 999 option is not supported for {game}"));
                }
                balloon_999 = true;
            } else if v == 0x61 {
                if !saito_match::capabilities::for_game(&game).real_op_auto_charge_toggle {
                    return Err(format!("auto charge option is not supported for {game}"));
                }
                real_op_auto_charge = true;
            } else if v == 0x62 {
                if !saito_match::capabilities::for_game(&game).elcpuls2_lc_toggle {
                    return Err(format!("elcpuls2 option is not supported for {game}"));
                }
                elcpuls2_lc = true;
            } else if v & 0xF0 == 0x50 {
                let cap = v & 0x0F;
                if !saito_match::abd_mode::chip_cap_allowed(&game, Some(cap)) {
                    return Err(format!("abd chip cap ({cap}) is not supported for {game}"));
                }
                abd_chip_cap = Some(cap);
            } else if v == 0x42 {
                if !rulesets.legality.has_ds_only() {
                    return Err(format!("5DS option is not supported for {game}"));
                }
                allow_ds = true;
            } else if v == 0x43 {
                if !saito_match::capabilities::for_game(&game).ds_sun_toggle {
                    return Err(format!("sun option is not supported for {game}"));
                }
                sun_enabled = false;
            } else if v == 0x44 {
                if !saito_match::capabilities::for_game(&game).ds_shout_toggle {
                    return Err(format!("ds shout max option is not supported for {game}"));
                }
                ds_shout_max_only = true;
            } else if v == 0x45 {
                if !saito_match::capabilities::for_game(&game).dimming_counter_toggle {
                    return Err(format!("dimming counter option is not supported for {game}"));
                }
                let raw: u8 = r.get().map_err(bad)?;
                dimming_counter = saito_match::DimmingCounterMode::from_u8(raw)
                    .ok_or_else(|| format!("dimming counter: unknown mode ({raw})"))?;
            } else if v == 0x49 {
                if !saito_match::capabilities::for_game(&game).stage_weight_class {
                    return Err(format!("stage weight class option is not supported for {game}"));
                }
                let raw: u8 = r.get().map_err(bad)?;
                stage_weight_class = saito_match::StageWeightClass::from_u8(raw)
                    .ok_or_else(|| format!("stage weight class: unknown mode ({raw})"))?;
            } else if v == 0x4A {
                let raw: u8 = r.get().map_err(bad)?;
                tournament_intro = saito_battle::setup::TournamentIntroMode::from_u8(raw)
                    .ok_or_else(|| format!("tournament intro: unknown mode ({raw})"))?;
            } else if v == 0x4C {
                modern_mode = true;
            } else if v == 0x46 {
                if !saito_match::capabilities::for_game(&game).foldrbak_once_toggle {
                    return Err(format!("foldrbak once option is not supported for {game}"));
                }
                foldrbak_once = true;
            } else if v == 0x47 {
                if !saito_match::capabilities::for_game(&game).pa_limit_toggle {
                    return Err(format!("pa limit option is not supported for {game}"));
                }
                let raw: u8 = r.get().map_err(bad)?;
                pa_limit = saito_battle::setup::PaLimit::from_u8(raw)
                    .ok_or_else(|| format!("pa limit: unknown mode ({raw})"))?;
            } else if v == 0x48 {
                let fact_count = r.uvarint().map_err(bad)?;
                for _ in 0..fact_count.min(256) {
                    let fact: String = r.get().map_err(bad)?;
                    let g_count = r.uvarint().map_err(bad)?;
                    let mut groups = Vec::new();
                    for _ in 0..g_count.min(256) {
                        let n = r.uvarint().map_err(bad)?;
                        let names = (0..n.min(256)).map(|_| r.get::<String>().map_err(bad)).collect::<Result<Vec<_>, _>>()?;
                        groups.push(names);
                    }
                    exclusive_names.push((fact, groups));
                }
            } else {
                let rank = saito_match::RandomRank::from_u8(v)
                    .ok_or_else(|| format!("random battle: unknown rank ({v})"))?;
                if !saito_match::random_battle::supported(&game) {
                    return Err(format!("random battle is not supported for {game}"));
                }
                random_battle = Some(rank);
            }
        }
        r.finish().map_err(bad)?;
        if content.game() != game || rulesets.game() != game {
            return Err(format!("a match of {game}, and this side has {}'s content", content.game()));
        }
        // (Named as this side names its rules: a preset's, else the other player's.)
        let mut parsed_ruleset = Ruleset::of_names(rulesets, content, RulesetName::Theirs, one_per_build, &banned, &banned_by)?;
        parsed_ruleset.apply_exclusive_names(rulesets, content, &exclusive_names)?;
        custom_limits.validate_names(content, &game)?;
        parsed_ruleset.limits = custom_limits;
        parsed_ruleset.allow_ds = allow_ds;
        parsed_ruleset.foldrbak_once = foldrbak_once;
        parsed_ruleset.pa_limit = pa_limit;
        let ruleset = rulesets.named_here(parsed_ruleset);
        // (The rounds as a match's checks hold them: a stage stated is a
        // link battle's, and one left is the rules' to pick.)
        if let Some(problem) = saito_match::check::check_rounds(content, &game, &rounds).into_iter().next() {
            return Err(problem);
        }
        Ok(Settings { game, rounds, backgrounds, ruleset, open_setups, custom_screen_time, random_battle, abd_mode, abd_chip_cap, cs_prob_fix, all_guard_disabled, dark_cut_in_fix, elcpuls2_lc, cut_in_enabled, prism_flash, balloon_999, real_op_auto_charge, dimming_counter, stage_weight_class, sun_enabled, ds_shout_max_only, tournament_intro, modern_mode })
    }

    /// The settings' hash, of their bytes.
    pub fn hash(&self, content: &Content) -> [u8; 32] {
        Sha256::digest(self.to_bytes(content)).into()
    }
}
