//! Exporting a `saito_match::Side` to a 64 KiB Japanese EXE6 `.sav` file (`S-173`).
//!
//! Uses clean default JP save images (MegaMan Gregar/Falzar + all 12 Link Navi JP templates) so the
//! resulting `.sav` boots cleanly in GBA emulators and netplay tools while carrying the build's exact
//! operated navi, folder, Regular/Tag chips, NaviCust layout, Patch Cards, Beast Out/Crosses, and stats.

use crate::codec::Ids;
use crate::{Compat, GameVersion};
use saito_battle::content::Content;
use saito_content_api::{ChipHandle, Data, EntryHandle, FormHandle, Registry};
use saito_match::facts::Stated;
use saito_match::{Side, ids};

const SAV_SIZE: usize = 65536;
const IMAGE_START: usize = 0x100;
const IMAGE_SIZE: usize = crate::save::IMAGE_SIZE;

const MASK: usize = 0x1064;
const SHIFT: usize = 0x1060;
const SP_TIMES: usize = 0x18C0;
const BUG_FRAGS_MASK: usize = 0x18B8;
const NAVI: usize = 0x1B81;
const BUG_FRAGS: usize = 0x1BE0;
const NAVI_CODE: usize = 0x1C34;
const CHECKSUM: usize = 0x1C6C;
const EVENT_FLAGS: usize = crate::save::EVENT_FLAGS;
const FOLDERS: usize = crate::save::FOLDERS;
const KEY_ITEMS: usize = crate::save::KEY_ITEMS;
const NAVICUST_COLOR_BAR: usize = 0x0090;
const NAVICUST_GRID: usize = 0x414C;
const NAVICUST: usize = crate::save::NAVICUST;
const NAVI_STATS: usize = crate::save::NAVI_STATS;
const NAVI_STATS_SIZE: usize = crate::save::NAVI_STATS_SIZE;
const BUG_FRAGS_ANTICHEAT: usize = 0x5030;
const CARD_COUNT: usize = crate::save::CARD_COUNT;
const CARDS: usize = crate::save::CARDS;
const MAX_CARDS: usize = 0x30;

const JP_SHIFTED: std::ops::Range<usize> = 0x414C..0x513C;
const JP_SHIFT: usize = 0x40;

const COMPRESSED_FLAG: u16 = 0x2660;
const BEAST_OUT_FLAG: u16 = 0xE0;
const NAVI_CODE_FLAG: u16 = 0x163;
const GREGAR_CROSSES: u16 = 0xE2;
const FALZAR_CROSSES: u16 = 0xE7;
const NAVI_CODES: u32 = 15;

const TMPL_G_JP: &[u8] = include_bytes!("../templates/g_jp.raw");
const TMPL_F_JP: &[u8] = include_bytes!("../templates/f_jp.raw");
const TMPL_HEATMAN_G_JP: &[u8] = include_bytes!("../templates/heatman_g_jp.raw");
const TMPL_ELECMAN_G_JP: &[u8] = include_bytes!("../templates/elecman_g_jp.raw");
const TMPL_SLASHMAN_G_JP: &[u8] = include_bytes!("../templates/slashman_g_jp.raw");
const TMPL_ERASEMAN_G_JP: &[u8] = include_bytes!("../templates/eraseman_g_jp.raw");
const TMPL_CHARGEMAN_G_JP: &[u8] = include_bytes!("../templates/chargeman_g_jp.raw");
const TMPL_PROTOMAN_G_JP: &[u8] = include_bytes!("../templates/protoman_g_jp.raw");
const TMPL_SPOUTMAN_F_JP: &[u8] = include_bytes!("../templates/spoutman_f_jp.raw");
const TMPL_TOMAHAWKMAN_F_JP: &[u8] = include_bytes!("../templates/tomahawkman_f_jp.raw");
const TMPL_TENGUMAN_F_JP: &[u8] = include_bytes!("../templates/tenguman_f_jp.raw");
const TMPL_GROUNDMAN_F_JP: &[u8] = include_bytes!("../templates/groundman_f_jp.raw");
const TMPL_DUSTMAN_F_JP: &[u8] = include_bytes!("../templates/dustman_f_jp.raw");
const TMPL_PROTOMAN_F_JP: &[u8] = include_bytes!("../templates/protoman_f_jp.raw");

/// Convert a Saito NaviCust color name to EXE6's color bar byte (`1..=6`).
pub fn color_bar_byte(name: &str) -> Option<u8> {
    match name {
        "white" => Some(1),
        "yellow" => Some(2),
        "pink" => Some(3),
        "red" => Some(4),
        "blue" => Some(5),
        "green" => Some(6),
        _ => None,
    }
}

fn jp_at(us: usize) -> usize {
    if JP_SHIFTED.contains(&us) { us - JP_SHIFT } else { us }
}

fn template_bytes(version: GameVersion, navi_key: &str) -> Result<&'static [u8], String> {
    let bytes = match (version, navi_key) {
        (GameVersion::Gregar, "megaman") => TMPL_G_JP,
        (GameVersion::Falzar, "megaman") => TMPL_F_JP,
        (GameVersion::Gregar, "heatman") => TMPL_HEATMAN_G_JP,
        (GameVersion::Gregar, "elecman") => TMPL_ELECMAN_G_JP,
        (GameVersion::Gregar, "slashman") => TMPL_SLASHMAN_G_JP,
        (GameVersion::Gregar, "eraseman") => TMPL_ERASEMAN_G_JP,
        (GameVersion::Gregar, "chargeman") => TMPL_CHARGEMAN_G_JP,
        (GameVersion::Gregar, "protoman") => TMPL_PROTOMAN_G_JP,
        (GameVersion::Falzar, "spoutman") => TMPL_SPOUTMAN_F_JP,
        (GameVersion::Falzar, "tomahawkman") => TMPL_TOMAHAWKMAN_F_JP,
        (GameVersion::Falzar, "tenguman") => TMPL_TENGUMAN_F_JP,
        (GameVersion::Falzar, "groundman") => TMPL_GROUNDMAN_F_JP,
        (GameVersion::Falzar, "dustman") => TMPL_DUSTMAN_F_JP,
        (GameVersion::Falzar, "protoman") => TMPL_PROTOMAN_F_JP,
        _ => return Err(format!("EXE6 has no JP save template for {version:?} navi {navi_key:?}")),
    };
    Ok(bytes)
}

fn set_event_flag(image: &mut [u8], flag: u16, on: bool) {
    let byte = EVENT_FLAGS + (flag >> 3) as usize;
    let mask = 0x80u8 >> (flag & 7);
    if on {
        image[byte] |= mask;
    } else {
        image[byte] &= !mask;
    }
}

fn program_colors<'a>(content: &'a Content, program: EntryHandle) -> Vec<&'a str> {
    match content.defs.definitions.get(Registry::Entry, &content.defs.entry(program).key).map(|d| d.spec.field("colors")) {
        Some(Data::List(colors)) => colors.iter().filter_map(|c| c.str()).collect(),
        _ => Vec::new(),
    }
}

fn record_field<'a>(fields: &'a [(String, Stated)], name: &str) -> Option<&'a Stated> {
    fields.iter().find(|(k, _)| k == name).map(|(_, v)| v)
}

/// Export `side` as a 64 KiB Japanese EXE6 `.sav` for `version`.
pub fn export_sav(
    compat: &Compat,
    content: &Content,
    side: &Side,
    version: GameVersion,
    navicust_grid: Option<&[[u8; 7]; 7]>,
    color_bar: &[u8],
) -> Result<Vec<u8>, String> {
    let ids = Ids::new(content, compat);
    let navi_handle = side.navi(content);
    let navi_key = ids::local(&content.defs.navi(navi_handle).key);
    let navi_num = ids.navi_number(navi_handle);
    let link_navi = !content.navi(navi_handle).changes_form();

    let tmpl = template_bytes(version, navi_key)?;
    if tmpl.len() != IMAGE_SIZE {
        return Err(format!("invalid EXE6 template size: {}", tmpl.len()));
    }
    let mut image = tmpl.to_vec();

    // Operated navi & navi code level.
    image[NAVI] = navi_num;
    match side.level(content) {
        Some(level) if (level as u32) < NAVI_CODES => {
            set_event_flag(&mut image, NAVI_CODE_FLAG, true);
            let code = 0x141u32 + NAVI_CODES * navi_num as u32 + level as u32;
            image[NAVI_CODE..NAVI_CODE + 4].copy_from_slice(&code.to_le_bytes());
        }
        _ => {
            if !link_navi {
                set_event_flag(&mut image, NAVI_CODE_FLAG, false);
            }
        }
    }

    // Operated navi's NaviStats block (JP offset shifted by -0x40).
    let stats_off = jp_at(NAVI_STATS) + if navi_num == 0 { 0 } else { NAVI_STATS_SIZE };

    // Folder 0 equipped, Regular chip, Tag chips.
    image[stats_off + 0x2D] = 0;
    let folder = side.folder(content);
    for (slot, entry) in folder.chips.iter().enumerate() {
        let packed = match entry {
            Some(c) => {
                let key = ids::local(&content.defs.chip(c.id).key);
                let id = compat.chips.get(key).ok_or_else(|| format!("EXE6 compat has no chip {key:?}"))?.id;
                ((c.code.0 as u16) << 9) | (id & 0x1FF)
            }
            None => 0u16,
        };
        let at = FOLDERS + 2 * slot;
        image[at..at + 2].copy_from_slice(&packed.to_le_bytes());
    }
    image[stats_off + 0x2E] = folder.regular.filter(|&r| r < 30).unwrap_or(0xFF);
    let [t1, t2] = match folder.tags {
        Some((a, b)) if a < 30 && b < 30 => [a, b],
        _ => [0xFF, 0xFF],
    };
    image[stats_off + 0x56] = t1;
    image[stats_off + 0x57] = t2;

    // MegaMan-only unlocks, NaviCust, Patch Cards, and base HP.
    if !link_navi {
        let beast_out = match side.facts.get(content, "beast_out") {
            Some(Stated::Flag(on)) => on,
            _ => true,
        };
        set_event_flag(&mut image, BEAST_OUT_FLAG, beast_out);

        let version_crosses = content
            .navi(navi_handle)
            .forms
            .as_ref()
            .map(|f| f.listed(version.name()))
            .unwrap_or_default();
        let owned_forms: Vec<FormHandle> = match side.facts.get(content, "crosses") {
            Some(stated) => stated.defs().into_iter().map(FormHandle).collect(),
            None => Vec::new(),
        };
        let first_flag = match version {
            GameVersion::Gregar => GREGAR_CROSSES,
            GameVersion::Falzar => FALZAR_CROSSES,
        };
        for (i, &form) in version_crosses.iter().take(5).enumerate() {
            set_event_flag(&mut image, first_flag + i as u16, owned_forms.contains(&form));
        }

        // NaviCust expansions, list, compression flags, materialized 7x7 grid, and color bar.
        let expansions = match side.facts.get(content, "navicust_expansions") {
            Some(Stated::Number(n)) => n.clamp(0, 2) as u8,
            _ => 2,
        };
        image[KEY_ITEMS + crate::save::EXP_MEMORY as usize] = expansions;

        let nc_list = jp_at(NAVICUST);
        let nc_grid = jp_at(NAVICUST_GRID);
        image[nc_list..nc_list + 8 * crate::save::NAVICUST_PARTS].fill(0);
        image[nc_grid..nc_grid + 0x44].fill(0);
        image[NAVICUST_COLOR_BAR..NAVICUST_COLOR_BAR + 6].fill(0);
        for part_id in 0..=255u16 {
            set_event_flag(&mut image, COMPRESSED_FLAG + part_id, false);
        }
        if let Some(Stated::List(items)) = side.facts.get(content, "navicust_programs") {
            for (idx, item) in items.iter().take(crate::save::NAVICUST_PARTS).enumerate() {
                let Stated::Record(fields) = item else { continue };
                let Some(Stated::Def(Registry::Entry, Some(h))) = record_field(fields, "program") else { continue };
                let program = EntryHandle(*h);
                let key = content.defs.entry(program).id();
                let colors = program_colors(content, program);
                let color_name = match record_field(fields, "color") {
                    Some(Stated::Variant(Some(c))) => c.as_str(),
                    _ => colors.first().copied().unwrap_or_default(),
                };
                let color_idx = colors.iter().position(|&c| c == color_name).ok_or_else(|| format!("EXE6 NaviCust {key:?} has no color {color_name:?}"))?;
                let prog_num = *compat.navicust.programs.get(key).ok_or_else(|| format!("EXE6 compat has no NaviCust program {key:?}"))?;
                let part_id = prog_num * 4 + color_idx as u8;
                let x = match record_field(fields, "x") {
                    Some(Stated::Number(n)) => *n,
                    _ => 0,
                };
                let y = match record_field(fields, "y") {
                    Some(Stated::Number(n)) => *n,
                    _ => 0,
                };
                let rot = match record_field(fields, "rotation") {
                    Some(Stated::Number(n)) => *n,
                    _ => 0,
                };
                let compressed = matches!(record_field(fields, "compressed"), Some(Stated::Flag(true)));
                if !(0..=6).contains(&x) || !(0..=6).contains(&y) || !(0..=3).contains(&rot) {
                    return Err(format!("EXE6 NaviCust part {key:?} at ({x}, {y}) rot {rot} is out of bounds"));
                }
                let at = nc_list + 8 * idx;
                image[at..at + 8].copy_from_slice(&[part_id, 0, 0, x as u8, y as u8, rot as u8, u8::from(compressed), 0]);
                if compressed {
                    set_event_flag(&mut image, COMPRESSED_FLAG + part_id as u16, true);
                }
            }
        }
        if let Some(grid) = navicust_grid {
            for (y, row) in grid.iter().enumerate() {
                for (x, &cell) in row.iter().enumerate() {
                    image[nc_grid + 7 * y + x] = cell;
                }
            }
        }
        for (slot, &b) in color_bar.iter().take(6).enumerate() {
            image[NAVICUST_COLOR_BAR + slot] = b;
        }

        // Patch cards.
        image[CARD_COUNT] = 0;
        image[CARDS..CARDS + MAX_CARDS].fill(0);
        if let Some(Stated::List(items)) = side.facts.get(content, "patch_cards") {
            let mut count = 0usize;
            for item in items.iter().take(MAX_CARDS) {
                let Some(&h) = item.defs().first() else { continue };
                let key = content.defs.entry(EntryHandle(h)).id();
                let num = compat.patch_card_number(key).ok_or_else(|| format!("EXE6 compat has no patch card {key:?}"))?;
                image[CARDS + count] = num & 0x7F;
                count += 1;
            }
            image[CARD_COUNT] = count as u8;
        }

        if let Some(Stated::Number(hp)) = side.facts.get(content, "hp") {
            let hp = hp.clamp(1, 1000) as u16;
            image[stats_off + 0x3E..stats_off + 0x40].copy_from_slice(&hp.to_le_bytes());
        }
    }

    // Shared stats: RegUp, Sun, BugFrags (+ anticheat mirror), SP times.
    if let Some(Stated::Number(reg)) = side.facts.get(content, "reg_up") {
        image[stats_off + 0x09] = reg.clamp(0, 99) as u8;
    }
    if let Some(Stated::Flag(sun)) = side.facts.get(content, "sun") {
        image[stats_off + 0x22] = u8::from(sun);
    }
    if let Some(Stated::Number(frags)) = side.facts.get(content, "bug_frags") {
        let count = frags.clamp(0, 9999) as u32;
        image[BUG_FRAGS..BUG_FRAGS + 4].copy_from_slice(&count.to_le_bytes());
        let ac_mask = u32::from_le_bytes(image[BUG_FRAGS_MASK..BUG_FRAGS_MASK + 4].try_into().unwrap());
        let ac_at = jp_at(BUG_FRAGS_ANTICHEAT);
        image[ac_at..ac_at + 4].copy_from_slice(&(ac_mask ^ count).to_le_bytes());
    }
    if let Some(Stated::List(items)) = side.facts.get(content, "sp_times")
        && !items.is_empty()
    {
        for item in items {
            let Stated::Record(fields) = item else { continue };
            let Some(Stated::Def(Registry::Chip, Some(h))) = record_field(&fields, "chip") else { continue };
            let Some(Stated::Number(frames)) = record_field(&fields, "frames") else { continue };
            let key = ids::local(&content.defs.chip(ChipHandle(*h)).key);
            if let Some(&slot) = compat.records.sp_slots.get(key)
                && (slot as usize) < 20
            {
                let at = SP_TIMES + 2 * slot as usize;
                image[at..at + 2].copy_from_slice(&((*frames).clamp(0, 0xFFFF) as u16).to_le_bytes());
            }
        }
    }

    // Checksum + mask + wrap into 64 KiB .sav at 0x100.
    image[SHIFT..SHIFT + 4].fill(0);
    image[CHECKSUM..CHECKSUM + 4].fill(0);
    let sum: u32 = image.iter().map(|&b| b as u32).sum();
    let checksum = sum.wrapping_add(match version {
        GameVersion::Gregar => 0x72,
        GameVersion::Falzar => 0x18,
    });
    image[CHECKSUM..CHECKSUM + 4].copy_from_slice(&checksum.to_le_bytes());

    let mask_word: [u8; 4] = image[MASK..MASK + 4].try_into().unwrap();
    for b in &mut image {
        *b ^= mask_word[0];
    }
    image[MASK..MASK + 4].copy_from_slice(&mask_word);

    let mut sav = vec![0u8; SAV_SIZE];
    sav[IMAGE_START..IMAGE_START + IMAGE_SIZE].copy_from_slice(&image);
    Ok(sav)
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_match::build::Builds;
    use saito_match::testing::exe6_content;

    #[test]
    fn all_exe6_templates_produce_valid_round_trip_saves() {
        let content = exe6_content();
        let compat = Compat::exe6();
        let builds = Builds::of(&content, "exe6").unwrap();

        for (version, name) in [(GameVersion::Gregar, "gregar"), (GameVersion::Falzar, "falzar")] {
            let side = builds.new_build(&content, name).unwrap();
            let sav = export_sav(compat, &content, &side, version, None, &[]).unwrap();
            assert_eq!(sav.len(), SAV_SIZE);
            let parsed = crate::save::Save::read(&sav).unwrap();
            assert_eq!((parsed.version(), parsed.region()), (version, crate::save::Region::Jp));
            let mut round = Side::fresh(&content, "exe6").unwrap();
            let notes = crate::import::import(compat, &content, &mut round, &parsed).unwrap();
            assert!(notes.is_empty(), "{name}: {notes:?}");
            assert_eq!(round.folder(&content), side.folder(&content));
            assert_eq!(round.facts.get(&content, "crosses"), side.facts.get(&content, "crosses"));
        }

        // Gate Link Navi round-trip (e.g., HeatMan Gregar & SpoutMan Falzar & ProtoMan both versions).
        for (version, vname, navi_key) in [
            (GameVersion::Gregar, "gregar", "heatman"),
            (GameVersion::Gregar, "gregar", "protoman"),
            (GameVersion::Falzar, "falzar", "spoutman"),
            (GameVersion::Falzar, "falzar", "protoman"),
        ] {
            let mut side = builds.new_build(&content, vname).unwrap();
            let navi = ids::navi(&content, "exe6", navi_key).unwrap();
            side.set_navi(&content, navi).unwrap();
            let sav = export_sav(compat, &content, &side, version, None, &[]).unwrap();
            let parsed = crate::save::Save::read(&sav).unwrap();
            let mut round = Side::fresh(&content, "exe6").unwrap();
            let notes = crate::import::import(compat, &content, &mut round, &parsed).unwrap();
            assert!(notes.is_empty(), "{vname}/{navi_key}: {notes:?}");
            assert_eq!(round.navi(&content), navi);
            assert_eq!(round.level(&content), side.level(&content));
        }
    }
}
