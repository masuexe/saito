//! EXE2's binary battle & link records: the `0x80`-byte `BattleNaviStats` block
//! (`0x02009BF0 + 0x80 * side`), the 10 panel types (`0..=9`), the `0x24`-byte
//! turn chip block (`+0x40..+0x64`), and the `0x10`-byte SIO link packets
//! (`0x0200EAF0`, Types `1..=4`).

use crate::{Compat, Element, StyleType};

/// Size of a side's `BattleNaviStats` block in EWRAM (`0x02009BF0 + 0x80 * side`).
pub const BATTLE_NAVI_STATS: usize = 0x80;

/// Size of a side's turn chip block inside `BattleNaviStats` (`+0x40..+0x64`).
pub const HAND_BLOCK: usize = 0x24;

/// Number of chip slots in EXE2's turn chip block (`5` selectable + `1` sentinel).
pub const HAND_SLOTS: usize = 6;

/// Size of an EXE2 Link Battle (`SIO`) packet (`0x0200EAF0`).
pub const SIO_PACKET: usize = 0x10;

/// Decoded `0x80`-byte EXE2 `BattleNaviStats` (`0x0801114C` US / `0x08010FF0` JP).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BattleNaviStats {
    /// `+0x00`: 0-based effective Buster Attack (`0..4` = `1..5`, or `1,3,5,7,9` = `2,4,6,8,10` in Guts/HubStyle).
    pub attack_idx: u8,
    /// `+0x01`: 0-based effective Buster Rapid (`0..4`, forced to `0` in Guts/HubStyle).
    pub rapid_idx: u8,
    /// `+0x02`: 0-based Buster Charge (`0..4`; `0` disables Null-element charging).
    pub charge_idx: u8,
    /// `+0x03`: 0-based Style level (`0..2` = V1..V3).
    pub style_level: u8,
    /// `+0x04`: Style type (`0..5`).
    pub style_type: Option<StyleType>,
    /// `+0x05`: Style element (`0..4`).
    pub style_element: Option<Element>,
    /// `+0x17`: FloatShoes active (`0` off, `1`/`2` active).
    pub float_shoes: bool,
    /// `+0x38`: Initial HP on battle entry.
    pub init_hp: u16,
    /// `+0x3A`: Initial MaxHP on battle entry (halved in HubStyle).
    pub init_max_hp: u16,
    /// `+0x74`: Cumulative damage taken in battle (capped at `99,999`, compared by Turn-10 Judge).
    pub total_damage_taken: u32,
    pub raw: [u8; BATTLE_NAVI_STATS],
}

/// Decode a `0x80`-byte EXE2 `BattleNaviStats` block.
pub fn battle_navi_stats(b: &[u8; BATTLE_NAVI_STATS]) -> BattleNaviStats {
    let u16at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32at = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    BattleNaviStats {
        attack_idx: b[0x00],
        rapid_idx: b[0x01],
        charge_idx: b[0x02],
        style_level: b[0x03],
        style_type: StyleType::from_u8(b[0x04]),
        style_element: Element::from_u8(b[0x05]),
        float_shoes: b[0x17] != 0,
        init_hp: u16at(0x38),
        init_max_hp: u16at(0x3A),
        total_damage_taken: u32at(0x74),
        raw: *b,
    }
}

/// A panel as EXE2 stores it: panel type number (`0..=9`) and owner (`0` or `1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Panel {
    pub number: u8,
    pub alliance: u8,
}

/// Validate and construct an EXE2 panel (10 panel types `0..=9`, owner `0` or `1`).
pub fn panel(number: u8, alliance: u8) -> Result<Panel, String> {
    if alliance > 1 {
        return Err(format!("panel owner {alliance}"));
    }
    if number > 9 {
        return Err(format!("panel type {number}: EXE2's are 0 to 9"));
    }
    Ok(Panel { number, alliance })
}

/// A chip in a hand or turn queue: its table id and, where compat names it, its key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chip {
    pub id: u16,
    pub key: Option<String>,
}

/// EXE2's `0x24`-byte turn chip block (`BattleNaviStats + 0x40..+0x64`):
/// 6 `u16` chip IDs (`0xFFFF` empty), 6 `u16` base damages, 6 `u16` bonus damages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandBlock {
    pub ids: [Option<Chip>; HAND_SLOTS],
    pub damage: [u16; HAND_SLOTS],
    pub bonus: [u16; HAND_SLOTS],
}

/// Decode a `0x24`-byte EXE2 turn chip block.
pub fn hand_block(compat: &Compat, b: &[u8]) -> Result<HandBlock, String> {
    if b.len() != HAND_BLOCK {
        return Err(format!("an EXE2 hand block of {:#x} bytes, not {HAND_BLOCK:#x}", b.len()));
    }
    let u16s = |off: usize| -> [u16; HAND_SLOTS] {
        std::array::from_fn(|i| u16::from_le_bytes([b[off + 2 * i], b[off + 2 * i + 1]]))
    };
    let chip = |id: u16| Chip { id, key: compat.chip(id) };
    Ok(HandBlock {
        ids: u16s(0x00).map(|v| (v != 0xFFFF).then(|| chip(v))),
        damage: u16s(0x0C),
        bonus: u16s(0x18),
    })
}

/// Decoded EXE2 `0x10`-byte SIO Link Battle packet (`0x08006724` / `0x08006884` US).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SioPacket {
    /// Type `0x01`: Pre-battle init handshake.
    Init {
        title_badge: u8,
        attack_idx: u8,
        rapid_idx: u8,
        charge_idx: u8,
        style_level: u8,
        style_type: Option<StyleType>,
        style_element: Option<Element>,
        effective_max_hp: u16,
        encounter_or_rng: u32,
    },
    /// Type `0x02`: Turn chip IDs (`5 × u16`) + cursor + remaining hand count.
    TurnChipIds {
        chip_cursor: u8,
        chip_ids: [u16; 5],
        chips_left: u8,
    },
    /// Type `0x03`: Turn base attack values (`5 × u16`).
    TurnBaseAtk([u16; 5]),
    /// Type `0x04`: Turn bonus attack values (`5 × u16`).
    TurnBonusAtk([u16; 5]),
}

impl SioPacket {
    /// Decode a `0x10`-byte EXE2 SIO Link packet.
    pub fn from_bytes(b: &[u8]) -> Result<SioPacket, String> {
        let raw: [u8; SIO_PACKET] = b
            .try_into()
            .map_err(|_| format!("an EXE2 SIO packet of {:#x} bytes, not {SIO_PACKET:#x}", b.len()))?;
        let u16_5 = || -> [u16; 5] {
            std::array::from_fn(|i| u16::from_le_bytes([raw[2 + 2 * i], raw[3 + 2 * i]]))
        };
        match raw[0] {
            0x01 => Ok(SioPacket::Init {
                title_badge: raw[1],
                attack_idx: raw[2],
                rapid_idx: raw[3],
                charge_idx: raw[4],
                style_level: raw[5],
                style_type: StyleType::from_u8(raw[6]),
                style_element: Element::from_u8(raw[7]),
                effective_max_hp: u16::from_le_bytes([raw[8], raw[9]]),
                encounter_or_rng: u32::from_le_bytes(raw[12..16].try_into().unwrap()),
            }),
            0x02 => Ok(SioPacket::TurnChipIds {
                chip_cursor: raw[1],
                chip_ids: u16_5(),
                chips_left: raw[12],
            }),
            0x03 => Ok(SioPacket::TurnBaseAtk(u16_5())),
            0x04 => Ok(SioPacket::TurnBonusAtk(u16_5())),
            other => Err(format!("unknown EXE2 SIO packet type {other:#04x}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_battle_navi_stats_and_sio_packets() {
        let mut raw = [0u8; BATTLE_NAVI_STATS];
        raw[0x00] = 9; // HubStyle 2x Lv.5 attack -> 10
        raw[0x01] = 0; // forced Rapid Lv.1
        raw[0x02] = 4; // Charge Lv.5
        raw[0x03] = 0;
        raw[0x04] = 5; // HubStyle
        raw[0x05] = 0; // Null
        raw[0x38..0x3A].copy_from_slice(&500u16.to_le_bytes());
        raw[0x3A..0x3C].copy_from_slice(&500u16.to_le_bytes());
        raw[0x74..0x78].copy_from_slice(&340u32.to_le_bytes());
        let ns = battle_navi_stats(&raw);
        assert_eq!((ns.attack_idx, ns.rapid_idx, ns.charge_idx), (9, 0, 4));
        assert_eq!((ns.style_type, ns.style_element), (Some(StyleType::Hub), Some(Element::Null)));
        assert_eq!((ns.init_hp, ns.init_max_hp, ns.total_damage_taken), (500, 500, 340));

        assert_eq!(panel(5, 0), Ok(Panel { number: 5, alliance: 0 }));
        assert!(panel(10, 0).is_err());

        let mut pkt = [0u8; SIO_PACKET];
        pkt[0] = 0x01;
        pkt[1] = 3;
        pkt[2..8].copy_from_slice(&[9, 0, 4, 0, 5, 0]);
        pkt[8..10].copy_from_slice(&500u16.to_le_bytes());
        pkt[12..16].copy_from_slice(&0x0800_9B04u32.to_le_bytes());
        assert_eq!(
            SioPacket::from_bytes(&pkt).unwrap(),
            SioPacket::Init {
                title_badge: 3,
                attack_idx: 9,
                rapid_idx: 0,
                charge_idx: 4,
                style_level: 0,
                style_type: Some(StyleType::Hub),
                style_element: Some(Element::Null),
                effective_max_hp: 500,
                encounter_or_rng: 0x0800_9B04,
            }
        );
    }
}
