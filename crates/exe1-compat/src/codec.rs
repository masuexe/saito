//! EXE1's binary battle, ROM chip-table & SIO link records:
//! - `0x70`-byte `BattleNaviStats` (`0x020075F0 + 0x70 * side`),
//! - `0x10`-byte SIO link packets (`Init` `0x01`, `Chip` `0x02`, `Input` `0x04`),
//! - `0x1C`-byte `ChipDataTable` entries (`AREE 0x08007D70` / `AREJ 0x08007D3C`),
//! - `3` panel types (`0=normal`, `1=cracked`, `2=broken`).

use crate::{Armor, Element};

/// Size of one side's `BattleNaviStats` block in EWRAM (`0x020075F0` / `0x02007660`).
pub const BATTLE_NAVI_STATS: usize = 0x70;

/// Size of an EXE1 Link Battle (`SIO`) packet (`0x0200C1C0` / `0x020037D0`).
pub const SIO_PACKET: usize = 0x10;

/// Size of one `ChipDataTable` entry in ROM (`0x1C` = `28` bytes; no MB field in EXE1).
pub const CHIP_DATA_STRIDE: usize = 0x1C;

/// Number of hand chip slots (`5` selectable + `1` sentinel `0xFF`).
pub const HAND_SLOTS: usize = 6;

/// Decoded `0x70`-byte EXE1 `BattleNaviStats` (`AREE 0x080062B0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BattleNaviStats {
    /// `+0x01`: Number of chips queued this turn (`0..=5`).
    pub queued_chip_count: u8,
    /// `+0x06`: Active chip/attack element (`0..=4`).
    pub active_atk_elem: u8,
    /// `+0x07`: Current index into `+0x6A..+0x6F` hand slots.
    pub chip_cursor: u8,
    /// `+0x08`: Pending buster/counter action id.
    pub buster_queue_id: u8,
    /// `+0x09..+0x0B`: Buster levels `Attack`, `Rapid`, `Charge` (`0..=5`).
    pub atk: u8,
    pub rapid: u8,
    pub charge: u8,
    /// `+0x0C`: Active barrier/aura type (`0` none, `0x80..=0x82` Barrier/BblWrap/LeafShld).
    pub barrier_type: u8,
    /// `+0x0D`: Stealth/invisibility mode (`0..=3`).
    pub invis_mode: u8,
    /// `+0x0E`: Drain/poison status byte.
    pub drain_state: u8,
    /// `+0x0F`: Equipped Armor (`0` Normal, `2` Heat, `3` Aqua, `4` Wood).
    pub armor: Option<Armor>,
    /// `+0x10`: Buster charge accumulator (`0..=0xFFFF`).
    pub charge_acc: u16,
    /// `+0x12`: Latched charge accumulator on `B` release.
    pub charge_latched: u16,
    /// `+0x26`, `+0x28`: NetBattle initial HP & MaxHP (both loaded from `gPlayerState +0x1E`).
    pub net_cur_hp: u16,
    pub net_max_hp: u16,
    /// `+0x60..+0x69`: Queued chip buffer (`0xFF` = empty).
    pub chip_queue_ids: [u8; 10],
    /// `+0x6A..+0x6F`: Turn hand chip IDs (`0xFF` = empty).
    pub hand_slots: [u8; HAND_SLOTS],
    pub raw: [u8; BATTLE_NAVI_STATS],
}

/// Decode a `0x70`-byte EXE1 `BattleNaviStats` block.
pub fn battle_navi_stats(b: &[u8; BATTLE_NAVI_STATS]) -> BattleNaviStats {
    let u16at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    BattleNaviStats {
        queued_chip_count: b[0x01],
        active_atk_elem: b[0x06],
        chip_cursor: b[0x07],
        buster_queue_id: b[0x08],
        atk: b[0x09],
        rapid: b[0x0A],
        charge: b[0x0B],
        barrier_type: b[0x0C],
        invis_mode: b[0x0D],
        drain_state: b[0x0E],
        armor: Armor::from_u8(b[0x0F]),
        charge_acc: u16at(0x10),
        charge_latched: u16at(0x12),
        net_cur_hp: u16at(0x26),
        net_max_hp: u16at(0x28),
        chip_queue_ids: b[0x60..0x6A].try_into().unwrap(),
        hand_slots: b[0x6A..0x70].try_into().unwrap(),
        raw: *b,
    }
}

/// Decoded `0x1C`-byte ROM `ChipDataTable` entry (`AREE 0x08007D70` / `AREJ 0x08007D3C`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChipDataEntry {
    /// `+0x00..+0x04`: Up to 5 chip codes (`0..=25` = `'A'..'Z'`, `0xFF` = unused; no `'*'`).
    pub codes: [u8; 5],
    /// `+0x05`: Element (`0..=4`).
    pub element: Option<Element>,
    /// `+0x06`: `em00atk` family index (`raw[6] >> 2`, stored pre-multiplied by 4 in ROM).
    pub family: u8,
    /// `+0x07`: Subfamily / variant.
    pub subfamily: u8,
    /// `+0x08`: Star rarity (`0..=4` -> 1..=5 stars).
    pub rarity: u8,
    /// `+0x09`: Data Library index (`1..=176`, or `0xFF` for Buster / PA / unused).
    pub library: u8,
    /// `+0x0A..+0x0B`: Library sort key.
    pub sort_key: u16,
    /// `+0x0C..+0x0D`: Base attack damage.
    pub power: u16,
    /// `+0x10..+0x1B`: GBA ROM pointers (`icon`, `art`, `palette`).
    pub icon_ptr: u32,
    pub art_ptr: u32,
    pub pal_ptr: u32,
}

/// Decode one `0x1C`-byte EXE1 ROM `ChipDataTable` entry.
pub fn chip_data_entry(b: &[u8]) -> Result<ChipDataEntry, String> {
    let raw: [u8; CHIP_DATA_STRIDE] = b
        .try_into()
        .map_err(|_| format!("an EXE1 ChipData entry of {:#x} bytes, not {CHIP_DATA_STRIDE:#x}", b.len()))?;
    let u16at = |i: usize| u16::from_le_bytes([raw[i], raw[i + 1]]);
    let u32at = |i: usize| u32::from_le_bytes(raw[i..i + 4].try_into().unwrap());
    Ok(ChipDataEntry {
        codes: raw[0..5].try_into().unwrap(),
        element: Element::from_u8(raw[5]),
        family: raw[6] >> 2,
        subfamily: raw[7],
        rarity: raw[8],
        library: raw[9],
        sort_key: u16at(10),
        power: u16at(12),
        icon_ptr: u32at(16),
        art_ptr: u32at(20),
        pal_ptr: u32at(24),
    })
}

/// A panel as EXE1 represents it (`0` normal, `1` cracked, `2` broken; owner `0` or `1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Panel {
    pub number: u8,
    pub alliance: u8,
}

/// Validate and construct an EXE1 panel (`0..=2`, owner `0` or `1`).
pub fn panel(number: u8, alliance: u8) -> Result<Panel, String> {
    if alliance > 1 {
        return Err(format!("panel owner {alliance}"));
    }
    if number > 2 {
        return Err(format!("panel type {number}: EXE1 only has 0 (normal), 1 (cracked), 2 (broken)"));
    }
    Ok(Panel { number, alliance })
}

/// Decoded EXE1 `0x10`-byte SIO Link Battle packet (`AREE 0x08007994` / `0x080079C8` / `0x08007A98`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SioPacket {
    /// Type `0x01` (`SioBuildInitPkt`): initial Buster, full HP, random/host arena, and Armor.
    Init {
        attack_idx: u8,
        rapid_idx: u8,
        charge_idx: u8,
        cur_hp: u16,
        max_hp: u16,
        arena_id: u8,
        armor: Option<Armor>,
    },
    /// Type `0x02` (`SioBuildChipPkt`): cursor count, 6 post-PA chip IDs (u8), ADD flag (`1` if ADD used).
    TurnChips {
        chip_cursor: u8,
        chips: [u8; HAND_SLOTS],
        add_or_count: u8,
    },
    /// Type `0x04`: active battle per-frame input & sync header (`raw[2..6]`).
    FrameInput {
        header: [u8; 4],
        raw_tail: [u8; 10],
    },
}

impl SioPacket {
    /// Decode a `0x10`-byte EXE1 SIO Link packet.
    pub fn from_bytes(b: &[u8]) -> Result<SioPacket, String> {
        let raw: [u8; SIO_PACKET] = b
            .try_into()
            .map_err(|_| format!("an EXE1 SIO packet of {:#x} bytes, not {SIO_PACKET:#x}", b.len()))?;
        match raw[0] {
            0x01 => Ok(SioPacket::Init {
                attack_idx: raw[2],
                rapid_idx: raw[3],
                charge_idx: raw[4],
                cur_hp: u16::from_le_bytes([raw[6], raw[7]]),
                max_hp: u16::from_le_bytes([raw[8], raw[9]]),
                arena_id: raw[10],
                armor: Armor::from_u8(raw[11]),
            }),
            0x02 => Ok(SioPacket::TurnChips {
                chip_cursor: raw[2],
                chips: raw[3..9].try_into().unwrap(),
                add_or_count: raw[9],
            }),
            0x04 => Ok(SioPacket::FrameInput {
                header: raw[2..6].try_into().unwrap(),
                raw_tail: raw[6..16].try_into().unwrap(),
            }),
            other => Err(format!("unknown EXE1 SIO packet type {other:#04x}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_battle_navi_stats_chip_entry_and_sio_packets() {
        let mut raw = [0u8; BATTLE_NAVI_STATS];
        raw[0x01] = 3;
        raw[0x09..0x0C].copy_from_slice(&[5, 4, 3]);
        raw[0x0C] = 0x80; // Barrier
        raw[0x0F] = 2; // HeatArmr
        raw[0x10..0x12].copy_from_slice(&0x8000u16.to_le_bytes());
        raw[0x26..0x2A].copy_from_slice(&[0xE8, 0x03, 0xE8, 0x03]); // 1000 HP
        raw[0x6A..0x70].copy_from_slice(&[1, 4, 5, 0xFF, 0xFF, 0xFF]);
        let ns = battle_navi_stats(&raw);
        assert_eq!((ns.queued_chip_count, ns.atk, ns.rapid, ns.charge), (3, 5, 4, 3));
        assert_eq!((ns.barrier_type, ns.armor, ns.charge_acc), (0x80, Some(Armor::Heat), 0x8000));
        assert_eq!((ns.net_cur_hp, ns.net_max_hp), (1000, 1000));
        assert_eq!(ns.hand_slots, [1, 4, 5, 0xFF, 0xFF, 0xFF]);

        // ChipDataEntry for Cannon (ID 1): codes A..E (0..4), null, family 2 (raw 8), power 40
        let mut chip = [0xFFu8; CHIP_DATA_STRIDE];
        chip[0..5].copy_from_slice(&[0, 1, 2, 3, 4]);
        chip[5] = 0;
        chip[6] = 2 << 2;
        chip[7] = 0;
        chip[8] = 0;
        chip[9] = 1;
        chip[12..14].copy_from_slice(&40u16.to_le_bytes());
        let decoded_chip = chip_data_entry(&chip).unwrap();
        assert_eq!((decoded_chip.family, decoded_chip.power, decoded_chip.element), (2, 40, Some(Element::Null)));

        // SIO Init & Chip packets
        let mut p1 = [0u8; SIO_PACKET];
        p1[0] = 0x01;
        p1[1] = 0xFD;
        p1[2..5].copy_from_slice(&[4, 4, 4]);
        p1[6..10].copy_from_slice(&[0xE8, 0x03, 0xE8, 0x03]);
        p1[10] = 7;
        p1[11] = 3; // AquaArmr
        assert_eq!(
            SioPacket::from_bytes(&p1).unwrap(),
            SioPacket::Init {
                attack_idx: 4,
                rapid_idx: 4,
                charge_idx: 4,
                cur_hp: 1000,
                max_hp: 1000,
                arena_id: 7,
                armor: Some(Armor::Aqua),
            }
        );

        let mut p2 = [0u8; SIO_PACKET];
        p2[0] = 0x02;
        p2[1] = 0xFD;
        p2[2] = 0;
        p2[3..9].copy_from_slice(&[1, 1, 1, 0xFF, 0xFF, 0xFF]);
        p2[9] = 1; // ADD flag
        assert_eq!(
            SioPacket::from_bytes(&p2).unwrap(),
            SioPacket::TurnChips { chip_cursor: 0, chips: [1, 1, 1, 0xFF, 0xFF, 0xFF], add_or_count: 1 }
        );
    }
}
