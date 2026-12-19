//! Each game's compat crate reads its saves into the game's facts. The selected build's game
//! picks the reader, so importing a save from another game cannot switch the active game.
//!
//! What a save gives is then made a build, as the game's builds data says one is (`saito_match::build`): the
//! save's version with all that version sets (its whole form list, its Giga chips), each choice on the preset
//! the save is on ([`Imported::taken`] says which, where that changed what the save held: a light/dark value
//! of 100 is the dark preset's), and the facts no build states at the rules' defaults (a save's HP, Regular
//! memory and deletion times are none of a build's).
//!
//! What the readers say of a save in words is for the log alone; what a player is told is typed
//! ([`Imported`], [`Refused`]).

use saito_battle::content::Content;
use saito_match::Side;
use saito_match::build::{Builds, Taken};

/// A game's compat tables (`<content>/<game>/compat`), as its compat crate reads them: what a save of the game is
/// imported by, and the numbers its patch cards are printed with.
#[derive(Clone, Debug)]
pub enum Compat {
    Exe1(Box<exe1_compat::Compat>),
    Oss(Box<oss_compat::Compat>),
    Exe2(Box<exe2_compat::Compat>),
    Exe3(Box<exe3_compat::Compat>),
    Exe4(Box<exe4_compat::Compat>),
    Exe45(Box<exe45_compat::Compat>),
    Exe5(Box<exe5_compat::Compat>),
    Exe6(Box<exe6_compat::Compat>),
}

impl Compat {
    /// Game `game`'s compat tables in the content directory `content` (a bundle's, or the repository's content/),
    /// read; none where the game has no compat crate (no save import).
    pub fn of_content(game: &str, content: &std::path::Path) -> Option<Result<Compat, String>> {
        let said = |e: String| format!("{game}'s compat tables in {}: {e}", content.display());
        Some(match game {
            exe1_compat::ROOT => exe1_compat::Compat::of_content(content).map(|c| Compat::Exe1(Box::new(c))).map_err(said),
            oss_compat::ROOT => oss_compat::Compat::of_content(content).map(|c| Compat::Oss(Box::new(c))).map_err(said),
            exe2_compat::ROOT => exe2_compat::Compat::of_content(content).map(|c| Compat::Exe2(Box::new(c))).map_err(said),
            exe3_compat::ROOT => exe3_compat::Compat::of_content(content).map(|c| Compat::Exe3(Box::new(c))).map_err(said),
            exe4_compat::ROOT => exe4_compat::Compat::of_content(content).map(|c| Compat::Exe4(Box::new(c))).map_err(said),
            exe45_compat::ROOT => exe45_compat::Compat::of_content(content).map(|c| Compat::Exe45(Box::new(c))).map_err(said),
            exe5_compat::ROOT => exe5_compat::Compat::of_content(content).map(|c| Compat::Exe5(Box::new(c))).map_err(said),
            exe6_compat::ROOT => exe6_compat::Compat::of_content(content).map(|c| Compat::Exe6(Box::new(c))).map_err(said),
            _ => return None,
        })
    }
}

/// A save, made a build's side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Imported {
    pub side: Side,
    /// The presets the save was put on that changed what it held, each by its choice and its own id.
    pub taken: Vec<Taken>,
}

/// Why a file gives no build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// It is no save of the build's game (another game's, or no save at all).
    NotThisGames,
    /// It is the game's save, and no build could be made of it: the log says why.
    Failed,
}

/// A side of game `game` from the save in `file` (a .sav's bytes, or a raw save image as reference netplay
/// templates hold), as a build of the game is, by `compat`, the compat tables of the game's content.
pub fn side_of_save(compat: &Compat, content: &Content, builds: &Builds, file: &[u8]) -> Result<Imported, Refused> {
    side_of_save_inner(compat, content, builds, file, true)
}

/// Like [`side_of_save`], but does not log `Refused::NotThisGames` rejections (used when recursively scanning a
/// shared multi-game external save folder so other games' saves are skipped silently).
pub fn side_of_save_quiet(compat: &Compat, content: &Content, builds: &Builds, file: &[u8]) -> Result<Imported, Refused> {
    side_of_save_inner(compat, content, builds, file, false)
}

fn side_of_save_inner(compat: &Compat, content: &Content, builds: &Builds, file: &[u8], log_wrong_game: bool) -> Result<Imported, Refused> {
    let game = builds.game();
    let failed = |why: String| {
        crate::errors::log(&format!("importing a save of {game}"), &why);
        Refused::Failed
    };
    let mut side = Side::fresh(content, game).map_err(failed)?;
    // What the save holds: its version is the facts it gives (docs/design/versions.md §2.4: the souls or Crosses it
    // owns, EXE6's Cybeast, a Bass-Cross MegaMan card's variant), which its compat crate states.
    let notes = match compat {
        Compat::Exe6(compat) if game == exe6_compat::ROOT => {
            let save = read(game, file, exe6_compat::import::read, log_wrong_game)?;
            exe6_compat::import::import(compat, content, &mut side, &save).map_err(failed)?
        }
        Compat::Exe5(compat) if game == exe5_compat::ROOT => {
            let save = read(game, file, exe5_compat::import::read, log_wrong_game)?;
            exe5_compat::import::import(compat, content, game, &mut side, &save)
        }
        Compat::Exe4(compat) if game == exe4_compat::ROOT => {
            let save = read(game, file, exe4_compat::import::read, log_wrong_game)?;
            exe4_compat::import::import(compat, content, game, &mut side, &save)
        }
        Compat::Exe45(compat) if game == exe45_compat::ROOT => {
            let save = read(game, file, exe45_compat::import::read, log_wrong_game)?;
            exe45_compat::import::import(compat, content, &mut side, &save).map_err(failed)?
        }
        Compat::Exe3(compat) if game == exe3_compat::ROOT => {
            let save = read(game, file, exe3_compat::import::read, log_wrong_game)?;
            exe3_compat::import::import(compat, content, game, &mut side, &save)
        }
        Compat::Exe2(compat) if game == exe2_compat::ROOT => {
            let save = read(game, file, exe2_compat::import::read, log_wrong_game)?;
            exe2_compat::import::import(compat, content, game, &mut side, &save)
        }
        Compat::Exe1(compat) if game == exe1_compat::ROOT => {
            let save = read(game, file, exe1_compat::save::Save::read, log_wrong_game)?;
            exe1_compat::import::import(compat, content, &mut side, &save).map_err(failed)?
        }
        Compat::Oss(compat) if game == oss_compat::ROOT => {
            let save = read(game, file, oss_compat::save::Save::read, log_wrong_game)?;
            oss_compat::import::import(compat, content, &mut side, &save).map_err(failed)?
        }
        _ => return Err(failed(format!("{game} has no save import"))),
    };
    for note in notes {
        crate::errors::log(&format!("importing a save of {game}"), &note);
    }
    let taken = builds.settle(content, &mut side);
    let reset = builds.as_built(content, &mut side);
    if !reset.is_empty() {
        crate::errors::log(&format!("importing a save of {game}"), &format_args!("set to what every build has: {}", reset.join(", ")));
    }
    Ok(Imported { side, taken })
}

/// The auto battle data of the save in `file` alone, as `side`'s (its other facts kept).
#[allow(dead_code)] // (The auto battle tab's, which isn't built yet.)
pub fn auto_battle_of_save(compat: &Compat, content: &Content, builds: &Builds, file: &[u8], side: &mut Side) -> Result<(), Refused> {
    let game = builds.game();
    let said = match compat {
        Compat::Exe5(compat) if game == exe5_compat::ROOT => exe5_compat::import::auto_battle_of_save(compat, content, game, file, side),
        _ => Err(format!("{game}'s saves keep no auto battle data")),
    };
    match said {
        Ok(notes) => {
            for note in notes {
                crate::errors::log(&format!("importing a save's auto battle data of {game}"), &note);
            }
            builds.as_built(content, side);
            Ok(())
        }
        Err(why) => {
            crate::errors::log(&format!("importing a save's auto battle data of {game}"), &why);
            Err(Refused::NotThisGames)
        }
    }
}

/// The number patch card `id` (its key in the game's cards) is printed with and a save holds, as the game's compat
/// tables state it (`compat`, its content's patch-cards.toml): what a screen shows as the card's number. None: a
/// game whose compat states no such card.
pub fn card_number(compat: &Compat, id: &str) -> Option<u8> {
    match compat {
        Compat::Exe6(compat) => compat.patch_card_number(id),
        Compat::Exe5(compat) => compat.patch_card_number(id),
        Compat::Exe4(compat) => compat.patch_card_number(id),
        Compat::Exe3(_) | Compat::Exe2(_) | Compat::Exe1(_) | Compat::Oss(_) | Compat::Exe45(_) => None,
    }
}

fn read<S>(game: &str, file: &[u8], reader: fn(&[u8]) -> Result<S, String>, log_err: bool) -> Result<S, Refused> {
    reader(file).map_err(|why| {
        if log_err {
            crate::errors::log(&format!("reading a save of {game}"), &why);
        }
        Refused::NotThisGames
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use saito_match::build::Checked;
    use saito_match::facts::Stated;
    use saito_match::testing::{exe4_content, exe5_content, exe6_content};

    /// `game`'s compat tables, as the repository's content has them.
    pub(crate) fn compat(game: &str) -> Compat {
        Compat::of_content(game, &saito_content::index::content()).expect("a game with a compat crate").unwrap()
    }

    pub(crate) fn exe1_save(signature: &[u8; 20]) -> Vec<u8> {
        let mut file = vec![0u8; 0x8000];
        file[0x03FC..0x0410].copy_from_slice(signature);
        file[0x0227] = 3; // Aqua Armor
        file[0x022E..0x0230].copy_from_slice(&240u16.to_le_bytes());
        for (i, slot) in file[0x01C0..0x01FC].chunks_exact_mut(2).enumerate() {
            // Ten each of Cannon B, Sword S and WideSwrd K.
            slot.copy_from_slice(&[[1, 1], [4, 18], [5, 10]][i % 3]);
        }
        let sum = exe1_compat::save::compute_checksum(&file);
        file[0x03F0..0x03F4].copy_from_slice(&sum.to_le_bytes());
        file
    }

    #[test]
    fn exe1_import_verifies_the_entire_image_and_refuses_other_games() {
        let one = saito_match::testing::exe1_content();
        let builds = Builds::of(&one, "exe1").unwrap();
        let tables = compat("exe1");
        let read = |file: &[u8]| side_of_save_quiet(&tables, &one, &builds, file);
        let mut file = exe1_save(exe1_compat::save::NAME_US);
        let size = exe1_compat::save::IMAGE_SIZE;
        assert_eq!(read(&file[..size]).unwrap(), read(&file).unwrap());
        assert_eq!(read(&file[..size - 1]), Err(Refused::NotThisGames));
        file[size - 1] ^= 1;
        assert_eq!(read(&file), Err(Refused::NotThisGames));
        assert_eq!(read(&file[..size]), Err(Refused::NotThisGames));
        let wrong_game = exe1_save(b"ROCKMANEXE2 20011016");
        assert_eq!(read(&wrong_game), Err(Refused::NotThisGames));
        assert_eq!(card_number(&tables, "any"), None);
    }

    #[test]
    fn exe1_saves_import_as_playable_builds_with_battle_defaults() {
        let one = saito_match::testing::exe1_content();
        let builds = Builds::of(&one, "exe1").unwrap();
        let tables = compat("exe1");
        for signature in [exe1_compat::save::NAME_US, exe1_compat::save::NAME_JP] {
            let file = exe1_save(signature);
            let imported = side_of_save(&tables, &one, &builds, &file).unwrap();
            let side = &imported.side;
            assert!(imported.taken.is_empty());
            assert_eq!(side.facts.get(&one, "armor"), Some(Stated::Variant(Some("aqua".into()))));
            assert_eq!(side.facts.get(&one, "hp"), Some(Stated::Number(1000)));
            for field in ["buster_attack", "buster_rapid", "buster_charge"] {
                assert_eq!(side.facts.get(&one, field), Some(Stated::Number(5)));
            }
            let folder = side.folder(&one);
            assert_eq!((folder.regular, folder.tags), (None, None));
            for (i, slot) in folder.chips.iter().enumerate() {
                let chip = slot.unwrap();
                let key = saito_match::ids::local(&one.defs.chip(chip.id).key);
                assert_eq!((key, chip.code.letter()), [("cannon", 'B'), ("sword", 'S'), ("wideswrd", 'K')][i % 3]);
            }
            let checked = Checked::of(&one, "exe1", side);
            assert!(checked.problems.is_empty(), "{:?}", checked.problems);
        }
    }

    /// A build from each version's group of EXE4 and EXE5 has the six souls that version's save can have (its
    /// compat crate's soul flags, by its numbers of the forms): the forms whose own `version` is the group's.
    #[test]
    fn each_versions_souls_are_its_saves() {
        let souls = |content: &Content, game: &str, version: &str, number: &dyn Fn(&str) -> Option<u8>| {
            let side = Builds::of(content, game).unwrap().new_build(content, version).unwrap();
            let mut numbers: Vec<u8> = side.facts.get(content, "souls").unwrap().defs().iter().map(|&h| {
                let key = saito_match::ids::local(&content.defs.form(saito_content_api::FormHandle(h)).key);
                number(key).unwrap_or_else(|| panic!("{game}: compat has no soul {key}"))
            }).collect();
            numbers.sort();
            numbers
        };
        let four = exe4_content();
        let compat = exe4_compat::Compat::exe4();
        for version in [exe4_compat::Version::RedSun, exe4_compat::Version::BlueMoon] {
            let theirs: Vec<u8> = (1..=12).filter(|&n| version.soul_flag(n).is_some()).collect();
            assert_eq!(souls(&four, "exe4", version.name(), &|k| compat.form_number(k)), theirs, "{}", version.name());
        }
        let five = exe5_content();
        let compat = exe5_compat::Compat::exe5();
        for version in [exe5_compat::Version::Protoman, exe5_compat::Version::Colonel] {
            let theirs: Vec<u8> = (1..=12).filter(|&n| version.soul_flag(n).is_some()).collect();
            assert_eq!(souls(&five, "exe5", version.name(), &|k| compat.form_number(k)), theirs, "{}", version.name());
        }
    }

    /// A save of the build's game gives a build of what it holds (its souls, docs/design/versions.md §2.4); one
    /// of another game is refused. Its light/dark value takes the preset on its side of the game's line (100:
    /// dark), and the import says so, typed.
    #[test]
    fn a_save_gives_its_games_build() {
        let mut image = vec![0u8; exe5_compat::save::IMAGE_SIZE];
        image[0x29E0..0x29E0 + 20].copy_from_slice(b"REXE5TOB 20041006 US");
        image[0x554C..0x554C + 0xE0].fill(0xFF);
        image[0x52A8 + 0x44..0x52A8 + 0x46].copy_from_slice(&100u16.to_le_bytes());
        let five = exe5_content();
        let builds = Builds::of(&five, "exe5").unwrap();
        let imported = side_of_save(&compat("exe5"), &five, &builds, &image).unwrap();
        let side = &imported.side;
        assert_eq!((side.facts.get(&five, "karma"), side.facts.get(&five, "hp")), (Some(Stated::Number(0)), Some(Stated::Number(997))));
        assert_eq!(imported.taken, [Taken { choice: "light_dark".into(), preset: "dark".into(), was: Some(100) }]);
        // (A Team ProtoMan save without Soul Unison: no souls.)
        assert!(side.facts.get(&five, "souls").unwrap().defs().is_empty());
        // (Its folder is the save's, an empty one: what is wrong with it is the folder's to say.)
        let checked = Checked::of(&five, "exe5", side);
        assert!(checked.problems.iter().all(|p| p.field.as_deref() == Some("folder")), "{:?}", checked.problems);
        let six = exe6_content();
        assert_eq!(side_of_save(&compat("exe6"), &six, &Builds::of(&six, "exe6").unwrap(), &image), Err(Refused::NotThisGames));
    }

    /// EXE3 White and Blue saves import into valid `exe3` builds, while another game's save is refused for `exe3`
    /// and an EXE3 save is refused for `exe6`.
    #[test]
    fn exe3_white_and_blue_saves_give_valid_builds_and_cross_game_saves_are_refused() {
        let three = std::sync::Arc::new(saito_match::testing::defined(&["exe3"]).unwrap());
        let builds = Builds::of(&three, "exe3").unwrap();
        let exe3_compat_tables = compat("exe3");
        assert_eq!(card_number(&exe3_compat_tables, "canodumb"), None);

        let make_exe3_save = |version: exe3_compat::Version, style: exe3_compat::Style| {
            let mut img = vec![0u8; exe3_compat::save::IMAGE_SIZE];
            img[0x1E00..0x1E00 + 20].copy_from_slice(exe3_compat::save::NAME);
            img[0x1881] = style.pack();
            img[0x1882] = 0;
            img[0x1897] = 20;
            img[0x189C] = 0;
            img[0x189D] = 0;
            img[0x1A20] = 45; // base HP = 1000

            // Build a valid 30-chip folder from EXE3's starter build folder.
            let starter = builds.new_folder.clone();
            let c = exe3_compat::Compat::exe3();
            for (slot, entry) in starter.chips.iter().enumerate() {
                let chip = entry.expect("starter chip");
                let key = saito_match::ids::local(&three.defs.chip(chip.id).key);
                let id = c.chip_entry(key).unwrap().id;
                let at = 0x1410 + 4 * slot;
                img[at..at + 2].copy_from_slice(&id.to_le_bytes());
                img[at + 2] = chip.code.0;
            }

            // Place UnderSht (program 30, white => id 120) at col 2, row 2.
            img[0x1300..0x1300 + 8].copy_from_slice(&[30 * 4, 0, 2, 2, 0, 0, 0, 0]);
            img[0x1D90 + 5 * 2 + 2] = 1;

            let csum = exe3_compat::save::compute_checksum(&img, version);
            img[0x1DD8..0x1DDC].copy_from_slice(&csum.to_le_bytes());
            img
        };

        let white = make_exe3_save(
            exe3_compat::Version::White,
            exe3_compat::Style { kind: exe3_compat::StyleType::Ground, element: exe3_compat::Element::Heat },
        );
        let imported_white = side_of_save(&exe3_compat_tables, &three, &builds, &white).unwrap();
        assert_eq!(imported_white.side.facts.get(&three, "style_type"), Some(Stated::Variant(Some("ground".into()))));
        assert_eq!(imported_white.side.facts.get(&three, "style_element"), Some(Stated::Variant(Some("heat".into()))));
        assert_eq!(imported_white.side.facts.get(&three, "hp"), Some(Stated::Number(1000)));
        // `reg_up` is in `at_defaults`, so `as_built` resets it to 50.
        assert_eq!(imported_white.side.facts.get(&three, "reg_up"), Some(Stated::Number(50)));
        let checked_white = Checked::of(&three, "exe3", &imported_white.side);
        assert!(checked_white.problems.is_empty(), "{:?}", checked_white.problems);

        let blue = make_exe3_save(
            exe3_compat::Version::Blue,
            exe3_compat::Style { kind: exe3_compat::StyleType::Shadow, element: exe3_compat::Element::Aqua },
        );
        let imported_blue = side_of_save(&exe3_compat_tables, &three, &builds, &blue).unwrap();
        assert_eq!(imported_blue.side.facts.get(&three, "style_type"), Some(Stated::Variant(Some("shadow".into()))));
        assert_eq!(imported_blue.side.facts.get(&three, "style_element"), Some(Stated::Variant(Some("aqua".into()))));
        let checked_blue = Checked::of(&three, "exe3", &imported_blue.side);
        assert!(checked_blue.problems.is_empty(), "{:?}", checked_blue.problems);

        // Cross-game refusal: EXE5 save refused for EXE3, EXE3 save refused for EXE6.
        let mut exe5_img = vec![0u8; exe5_compat::save::IMAGE_SIZE];
        exe5_img[0x29E0..0x29E0 + 20].copy_from_slice(b"REXE5TOB 20041006 US");
        assert_eq!(side_of_save(&exe3_compat_tables, &three, &builds, &exe5_img), Err(Refused::NotThisGames));

        let six = exe6_content();
        assert_eq!(side_of_save(&compat("exe6"), &six, &Builds::of(&six, "exe6").unwrap(), &white), Err(Refused::NotThisGames));
    }

    #[test]
    fn exe45_save_imports_active_navi_actions_and_folder_and_refuses_other_games() {
        let forty_five = saito_match::testing::exe45_content();
        let builds = Builds::of(&forty_five, "exe45").unwrap();
        let tables = compat("exe45");
        assert_eq!(card_number(&tables, "any"), None);

        let mut file = vec![0u8; 0x10010];
        file[0x4BA8..0x4BA8 + exe45_compat::save::NAME.len()].copy_from_slice(exe45_compat::save::NAME);
        file[0x4AD1] = 7; // ProtoMan
        // Build a valid 30-chip folder from EXE4.5's starter folder.
        let c = exe45_compat::Compat::of_content(&saito_content::index::content()).unwrap();
        for (slot, entry) in builds.new_folder.chips.iter().enumerate() {
            let chip = entry.expect("starter chip");
            let key = saito_match::ids::local(&forty_five.defs.chip(chip.id).key);
            let id = c.chip(key).unwrap().id;
            let at = 0x7500 + 7 * 0x3C + 2 * slot;
            file[at..at + 2].copy_from_slice(&id.to_le_bytes());
        }
        let sbase = 0x8530 + 7 * 0x40;
        file[sbase + 0x05] = 2;
        file[sbase + 0x23] = 7;
        file[sbase + 0x32..sbase + 0x34].copy_from_slice(&600u16.to_le_bytes());
        file[sbase + 0x38] = 1; // R = shield
        file[sbase + 0x39] = 2; // L = charge
        file[0x61CC + 7 * 0x30 + 0x22] = 1;
        let mask_word = [0x4D, 0x7C, 0xB2, 0x5F];
        file[0x3C84..0x3C88].copy_from_slice(&mask_word);
        let csum = exe45_compat::save::compute_checksum(&file, 0);
        file[0x4B88..0x4B8C].copy_from_slice(&csum.to_le_bytes());
        for b in &mut file[..exe45_compat::save::IMAGE_SIZE] {
            *b ^= mask_word[0];
        }
        file[0x3C84..0x3C88].copy_from_slice(&mask_word);

        let imported = side_of_save(&tables, &forty_five, &builds, &file).unwrap();
        assert!(imported.taken.is_empty());
        assert_eq!(imported.side.stated_navi(&forty_five), saito_match::ids::navi(&forty_five, "exe45", "protoman"));
        assert_eq!(imported.side.facts.get(&forty_five, "action_r"), Some(Stated::Variant(Some("shield".into()))));
        assert_eq!(imported.side.facts.get(&forty_five, "action_l"), Some(Stated::Variant(Some("charge".into()))));
        // `as_built` resets `hp` and `buster_attack` to competitive defaults.
        assert_eq!(imported.side.facts.get(&forty_five, "hp"), Some(Stated::Number(0)));
        assert_eq!(imported.side.facts.get(&forty_five, "buster_attack"), Some(Stated::Number(0xFF)));
        assert_eq!(imported.side.folder(&forty_five), builds.new_folder);
        let checked = Checked::of(&forty_five, "exe45", &imported.side);
        assert!(checked.problems.is_empty(), "{:?}", checked.problems);

        // Unmasked raw image (e.g. `Save::image()` carrying a non-zero mask byte) also imports cleanly.
        let raw_image = exe45_compat::save::Save::read(&file).unwrap().image().to_vec();
        assert_eq!(side_of_save(&tables, &forty_five, &builds, &raw_image).unwrap(), imported);

        // Cross-game refusal: EXE1 save refused for EXE4.5, EXE4.5 save refused for EXE4.
        let exe1 = exe1_save(exe1_compat::save::NAME_JP);
        assert_eq!(side_of_save_quiet(&tables, &forty_five, &builds, &exe1), Err(Refused::NotThisGames));
        let four = exe4_content();
        assert_eq!(side_of_save_quiet(&compat("exe4"), &four, &Builds::of(&four, "exe4").unwrap(), &file), Err(Refused::NotThisGames));
    }
}
