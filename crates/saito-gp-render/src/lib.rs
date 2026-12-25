//! Pixel-accurate `240x160` GBA Battle Chip GP battle renderer and 60Hz live player.
//!
//! Pure software framebuffer rendering with zero UI/window dependencies, designed
//! to plug directly into Saito's main battle viewport, menu demo reel, and replay viewer.

pub mod assets;
pub mod render;
pub mod session;
pub mod text;

pub use assets::GpAssets;
pub use render::{
    FighterView, Frame, HEIGHT, HpTone, PipState, Portrait, RenderScene, WIDTH, render_scene,
};
pub use session::{
    AudioCue, BGM_FINAL_BATTLE, BGM_NAVI_BATTLE, BGM_RIVAL_BATTLE, BGM_VICTORY, GpSession, Lang,
    SFX_DAMAGE, SFX_GUARD, SFX_HIT, SFX_RECOVER, SFX_SLOT_IN,
};
pub use text::PixelFont;

#[cfg(test)]
mod tests {
    use super::*;
    use exegp_compat::{Catalog, Deck};
    use saito_gp_battle::{Side, Socket};
    use std::{env, fs};

    #[test]
    fn rejects_invalid_or_truncated_rom() {
        assert!(GpAssets::read(&[]).is_none());
        assert!(GpAssets::read(&vec![0xff; 0x800000]).is_none());
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn decodes_all_hud_floors_backgrounds_and_navis_on_both_regions() {
        for var in ["SAITO_EXEGP_ROM", "SAITO_EXEGP_US_ROM"] {
            let Some(path) = env::var_os(var) else {
                continue;
            };
            let rom = fs::read(path).unwrap();
            let mut assets = GpAssets::read(&rom)
                .unwrap_or_else(|| panic!("{var}: failed to decode GpAssets"));
            assert_eq!(assets.top_hud.tiles.len(), 96);
            assert_eq!(assets.dialog.prog_tiles.len(), 28);
            assert_eq!(assets.dialog.chip_hp_bar.len(), 7);
            assert_eq!(assets.floors.len(), 7);
            for bg_id in 0..57u8 {
                let bg = assets.background(bg_id);
                assert!(bg.is_some(), "{var}: failed to decode BG {bg_id}");
            }
            for chip_id in 1..=190u8 {
                let icon = assets.chip_icon(chip_id);
                assert!(icon.is_some(), "{var}: failed to decode ChipIcon {chip_id}");
            }
            for navi_id in 200..=248u8 {
                let navi = assets.navi(navi_id);
                assert!(navi.is_some(), "{var}: failed to decode Navi {navi_id}");
                let icon = assets.chip_icon(navi_id);
                assert!(icon.is_some(), "{var}: failed to decode Navi ChipIcon {navi_id}");
            }
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn renders_240x160_battle_frames_and_accepts_realtime_slot_in() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();
        let mut font = PixelFont::new();

        let left = [(0, 200), (1, 1), (3, 4), (6, 23), (exegp_compat::R, 4), (exegp_compat::L, 9)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let right = [(0, 226), (1, 1), (3, 145), (6, 19)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());

        let mut session =
            GpSession::new(catalog, [left, right], 0xe2ea, 0, 0, false, Lang::ZhHans).unwrap();
        let mut frame = Frame::new();

        // Opening frame renders cleanly with non-zero pixels across top HUD, stage, and dialogue box.
        let s0 = session.scene(&mut assets);
        render_scene(&mut assets, &mut font, &s0, &mut frame);
        assert_eq!(frame.rgba.len(), WIDTH * HEIGHT * 4);
        assert!(frame.rgba.iter().any(|&b| b != 0));

        // Queue a real-time R Slot-In press and run until the battle finishes cleanly.
        let mut pressed = false;
        for _ in 0..4000 {
            session.tick();
            if !pressed && session.battle().can_press(Socket::R) {
                assert!(session.press(Side::Left, Socket::R));
                pressed = true;
            }
            if session.finished().is_some() {
                break;
            }
        }
        assert!(pressed, "expected live Slot-In press window");
        assert!(session.finished().is_some(), "expected battle to reach KO/Decision");

        let end_scene = session.scene(&mut assets);
        render_scene(&mut assets, &mut font, &end_scene, &mut frame);
        assert_eq!(frame.rgba.len(), WIDTH * HEIGHT * 4);
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn invalid_slot_press_never_deadlocks_and_high_hp_never_overflows() {
        let mut rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        // P1-2: Set Navi 200 HP and Chip 1 HP to 16384 (u16 * 4 would overflow u16).
        let navi_hp_off = 0x2a1ae0 + 200 * 16;
        let chip_hp_off = 0x2a1ae0 + 16;
        rom[navi_hp_off..navi_hp_off + 2].copy_from_slice(&16384u16.to_le_bytes());
        rom[chip_hp_off..chip_hp_off + 2].copy_from_slice(&16384u16.to_le_bytes());
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();

        // P1-1: Only R socket is populated; L socket is empty.
        let left = [(0, 200), (1, 1), (exegp_compat::R, 4)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let mut session =
            GpSession::new(catalog, [left, Deck::default()], 0xe2ea, 0, 0, false, Lang::ZhHans)
                .unwrap();

        // Must render without u16 multiplication overflow.
        let s0 = session.scene(&mut assets);
        assert_eq!(s0.fighters[0].hp, 16384);

        // Pressing empty L socket must be rejected so pressing valid R still succeeds.
        assert!(!session.press(Side::Left, Socket::L));
        assert!(session.press(Side::Left, Socket::R));
    }
}
