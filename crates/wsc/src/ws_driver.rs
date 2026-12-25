//! Real-time Bandai WonderSwan Color sound sequencer for *Rockman EXE WS* (`F000:3786..445A`).
//!
//! Faithfully executes the original VBlank tick routine (`F000:3B9D`) at `75.4717 Hz`
//! and writes hardware PSG state into [`crate::psg::WsPsg`].

use crate::bank::{ExeWsBank, WsSong};
use crate::psg::WsPsg;

/// One of the 8 sequencer channel slots (`0..4` = SFX, `4..8` = BGM, `0x34` bytes each in RAM).
#[derive(Clone, Debug)]
struct WsChannel {
    /// Current word index from `track_base`; `0xFFFF` = stopped, `0x0000` = uninitialized.
    pc: u16,
    /// Low nibble = hardware channel (`0..3`); high nibble = vibrato table `1..15` (`0` = off).
    ch_vib: u8,
    /// Track start byte offset inside `ExeWsBank::song_blob`.
    track_base: usize,
    /// `+0x06`: low nibble = Bresenham skip speed (`0..15`); bit 4 (`0x10`) = half-step mode.
    speed_flags: u8,
    /// `+0x08`: base channel volume (`0..15` in low nibble).
    base_vol: u8,
    /// `+0x09`: remaining step count on current note/rest.
    duration: u8,
    /// `+0x0A`: Ch 3 sweep parameter (`high nibble = time`, `low nibble = index 1..15`).
    sweep: u8,
    /// `+0x0B`: Ch 4 noise enable (`!= 0`) / Ch 2 voice mode.
    mode_flag: u8,
    /// `+0x0C`: Ch 4 LFSR tap index (`0..7`).
    noise_tap: u8,
    /// `+0x0D`: active volume envelope ID in high nibble (`0x00` = off, `0x10..=0xA0` = env 1..10).
    env_id: u8,
    /// `+0x0E`: volume envelope total VBlank length.
    env_len: u8,
    /// `+0x0F`: volume envelope elapsed VBlanks (`0..=env_len`).
    env_pos: u8,
    /// `+0x10`: latched 11-bit base hardware period (`0` on rest).
    base_pitch: u16,
    /// `+0x12`: stereo max volume clamp (`high nibble = L max`, `low nibble = R max`).
    pan_clamp: u8,
    /// `+0x13`: vibrato start delay reload (in non-skipped steps).
    vib_delay: u8,
    /// `+0x14`: vibrato remaining delay steps.
    vib_cnt: u8,
    /// `+0x16..+0x1E`: 3 nested loop slots `(remaining_count, target_word_pc)`.
    loops: [(u8, u16); 3],
    /// `+0x22`: signed fade step counter (positive = fade in, negative = fade out).
    fade_steps: i8,
    /// `+0x23`: fade step reload interval.
    fade_reload: u8,
    /// `+0x24`: fade step countdown.
    fade_cnt: u8,
    /// `+0x25`: selected waveform ID (`0..159`).
    wave_id: u8,
    /// `+0x26`: current pre-clamp volume in high nibble (`0x00..=0xF0`).
    cur_vol: u8,
    /// `+0x28`: branch selector register (`0xA9`).
    branch_var: u8,
    /// `+0x29`: `0xAC` subroutine repeat counter.
    call_cnt: u8,
    /// `+0x2A`: `0xAC` return word PC (points back to the `0xAC` word).
    call_ret: u16,
    /// `+0x2C`: voice-mode hold flag (unused by BGM, kept for parity).
    voice_hold: u8,
    /// `+0x2D`: channel volume multiplier (`0x10` = 100%).
    vol_scale: u8,
    /// `+0x30`: Bresenham speed multiplier (`0x80` default).
    speed_scale: u8,
    /// `+0x32`: Bresenham fractional skip accumulator (threshold `0x0800`).
    speed_acc: u16,
}

impl Default for WsChannel {
    fn default() -> Self {
        Self {
            pc: 0xFFFF,
            ch_vib: 0,
            track_base: 0,
            speed_flags: 0x0F,
            base_vol: 0,
            duration: 0,
            sweep: 0,
            mode_flag: 0,
            noise_tap: 0,
            env_id: 0,
            env_len: 0,
            env_pos: 0,
            base_pitch: 0,
            pan_clamp: 0xFF,
            vib_delay: 0,
            vib_cnt: 0,
            loops: [(0, 0); 3],
            fade_steps: 0,
            fade_reload: 0,
            fade_cnt: 0,
            wave_id: 0,
            cur_vol: 0,
            branch_var: 0,
            call_cnt: 0,
            call_ret: 0,
            voice_hold: 0,
            vol_scale: 0x10,
            speed_scale: 0x80,
            speed_acc: 0,
        }
    }
}

/// Sequencer state for *Rockman EXE WS* (`F000:3786..445A`).
#[derive(Clone, Debug)]
pub(crate) struct WsSequencer {
    channels: [WsChannel; 8],
    /// `0x0181`: active channel enable bits (`0x11 << hw_ch`).
    active_mask: u8,
    /// `0x0184`: global VBlank frame counter (low 4 bits index vibrato table).
    frame_cnt: u8,
    /// `0x018C..0x018F`: last waveform ID loaded into hardware wave RAM per channel.
    hw_loaded_wave: [u8; 4],
}

impl Default for WsSequencer {
    fn default() -> Self {
        Self {
            channels: std::array::from_fn(|_| WsChannel::default()),
            active_mask: 0,
            frame_cnt: 0,
            hw_loaded_wave: [0xFF; 4],
        }
    }
}

impl WsSequencer {
    pub fn is_playing(&self) -> bool {
        self.channels.iter().any(|c| c.pc != 0xFFFF)
    }

    pub fn stop_all(&mut self, bank: &ExeWsBank, psg: &mut WsPsg) {
        for ch in &mut self.channels {
            *ch = WsChannel::default();
        }
        self.active_mask = 0;
        self.frame_cnt = 0;
        self.hw_loaded_wave = [0xFF; 4];
        let default_wave = bank.waveforms.first().copied().unwrap_or([0; 16]);
        psg.reset(default_wave, 0x00);
        psg.ch3_sweep_enable = true;
    }

    pub fn start(&mut self, song: &WsSong, bank: &ExeWsBank, psg: &mut WsPsg) {
        self.stop_all(bank, psg);
        for tr in &song.tracks {
            let slot = usize::from(tr.slot);
            if slot >= 8 {
                continue;
            }
            let hw_ch = tr.hw_ch & 0x03;
            let clear_mask = !(0x11u8 << hw_ch);
            self.active_mask &= clear_mask;
            psg.ch_enable &= !(1u8 << hw_ch);

            let mut ch = WsChannel::default();
            ch.pc = 0;
            ch.ch_vib = hw_ch;
            ch.track_base = tr.offset;
            ch.vol_scale = 0x10;
            self.channels[slot] = ch;
        }
        // Step tick 0 immediately so track headers initialize and initial notes/waves latch cleanly.
        self.step_tick(bank, psg);
    }

    /// Execute one VBlank tick (`F000:3B9D`).
    pub fn step_tick(&mut self, bank: &ExeWsBank, psg: &mut WsPsg) {
        let mut claimed_mask: u8 = 0;
        self.frame_cnt = self.frame_cnt.wrapping_add(1);

        for slot in 0..8 {
            if self.channels[slot].pc == 0xFFFF {
                continue;
            }
            let hw_ch = usize::from(self.channels[slot].ch_vib & 0x03);
            let ch_mask = 0x11u8 << hw_ch;

            if self.channels[slot].pc == 0 {
                self.init_track(slot, hw_ch, ch_mask, claimed_mask, bank, psg);
            } else {
                if self.channels[slot].voice_hold == 0 {
                    // Vibrato modulation (`3F3BF0..3F3C2C`).
                    let masked = (claimed_mask & ch_mask) != 0;
                    if !masked && self.channels[slot].vib_cnt == 0 {
                        let vib_hi = self.channels[slot].ch_vib & 0xF0;
                        if vib_hi != 0 {
                            let idx = usize::from((vib_hi - 0x10) | (self.frame_cnt & 0x0F));
                            let delta = i16::from(bank.vibrato_table[idx]);
                            let pitch = self.channels[slot].base_pitch.wrapping_add_signed(delta) & 0x07FF;
                            psg.hw[hw_ch].period = pitch;
                        }
                    }

                    // Rest silence & volume envelope (`3F3C2D..3F3CC6`).
                    if !masked {
                        if self.channels[slot].base_pitch == 0 {
                            self.channels[slot].cur_vol = 0;
                        }
                        if self.channels[slot].env_id != 0 && self.channels[slot].env_len != 0 {
                            let vol = eval_envelope(
                                bank,
                                self.channels[slot].env_id,
                                self.channels[slot].env_len,
                                self.channels[slot].env_pos,
                                self.channels[slot].base_vol,
                            );
                            self.channels[slot].cur_vol = vol;
                        }

                        // Write stereo volume to port `0x88 + hw_ch` (`3F3CDE..3F3D46`).
                        let (vl, vr) = compute_stereo_vol(
                            self.channels[slot].cur_vol,
                            self.channels[slot].pan_clamp,
                            self.channels[slot].vol_scale,
                        );
                        psg.hw[hw_ch].vol_l = vl;
                        psg.hw[hw_ch].vol_r = vr;
                    }

                    // Advance envelope position (`3F3D47..3F3D55`).
                    let len = self.channels[slot].env_len;
                    let next_pos = self.channels[slot].env_pos.wrapping_add(1);
                    self.channels[slot].env_pos = if next_pos < len { next_pos } else { len };
                }

                // Bresenham speed skip accumulator (`3F3D58..3F3DAA`).
                let speed = u16::from(self.channels[slot].speed_flags & 0x0F);
                let scale = u16::from(self.channels[slot].speed_scale);
                let acc = self.channels[slot].speed_acc.wrapping_add(speed.wrapping_mul(scale));
                if acc >= 0x0800 {
                    self.channels[slot].speed_acc = acc - 0x0800;
                } else {
                    self.channels[slot].speed_acc = acc;
                    self.step_fade(slot);
                    if self.channels[slot].vib_cnt != 0 {
                        self.channels[slot].vib_cnt -= 1;
                    }
                    self.channels[slot].duration = self.channels[slot].duration.wrapping_sub(1);
                    if self.channels[slot].duration == 0 {
                        self.channels[slot].vib_cnt = self.channels[slot].vib_delay;
                        self.fetch_events(slot, hw_ch, ch_mask, claimed_mask, bank, psg);
                    }
                }
            }

            claimed_mask |= ch_mask;
            // Ch 3 sweep low-period clamp (`3F3DB2..3F3E2A`).
            if hw_ch == 2 && psg.hw[2].period < 0x0096 {
                self.channels[slot].base_pitch = 0;
                psg.hw[2].period = 0;
            }
        }

        // Latch channel enable bits into port `0x90` (`3F3DD2..3F3DDD`).
        psg.ch_enable |= self.active_mask & 0x0F;
    }

    fn init_track(
        &mut self,
        slot: usize,
        hw_ch: usize,
        ch_mask: u8,
        claimed_mask: u8,
        bank: &ExeWsBank,
        psg: &mut WsPsg,
    ) {
        let base = self.channels[slot].track_base;
        let Some(hdr) = bank.song_blob.get(base..base + 4) else {
            self.channels[slot].pc = 0xFFFF;
            return;
        };
        let (h0, h1, h2, h3) = (hdr[0], hdr[1], hdr[2], hdr[3]);
        let ch = &mut self.channels[slot];
        ch.speed_acc = 0;
        ch.speed_scale = 0x80;
        ch.speed_flags = h0;

        if (hw_ch == 1 || hw_ch == 3) && h3 == 1 {
            ch.noise_tap = h1;
        } else {
            ch.wave_id = h1;
            self.hw_loaded_wave[hw_ch] = h1;
            if let Some(&wave) = bank.waveforms.get(usize::from(h1)) {
                psg.hw[hw_ch].wave = wave;
            }
        }

        ch.base_vol = h2;
        if hw_ch & 1 == 0 {
            ch.sweep = h3;
        } else {
            ch.mode_flag = h3;
        }
        ch.env_id = 0;
        ch.pan_clamp = 0xFF;
        ch.pc = 2;
        ch.vib_cnt = ch.vib_delay;
        self.fetch_events(slot, hw_ch, ch_mask, claimed_mask, bank, psg);
    }

    fn step_fade(&mut self, slot: usize) {
        let ch = &mut self.channels[slot];
        if ch.fade_steps == 0 {
            return;
        }
        ch.fade_cnt = ch.fade_cnt.wrapping_sub(1);
        if ch.fade_cnt != 0 {
            return;
        }
        let vol = ch.base_vol.rotate_right(4);
        if vol >= 0x10 {
            return;
        }
        let nib = vol & 0x0F;
        ch.fade_cnt = ch.fade_reload;
        if ch.fade_steps > 0 {
            ch.fade_steps -= 1;
            if nib != 0x0F {
                ch.base_vol = ch.base_vol.wrapping_add(0x10);
                ch.cur_vol = ch.base_vol;
            }
        } else {
            ch.fade_steps += 1;
            if nib != 0 {
                ch.base_vol = ch.base_vol.wrapping_sub(0x10);
                ch.cur_vol = ch.base_vol;
            }
        }
    }

    fn fetch_events(
        &mut self,
        slot: usize,
        hw_ch: usize,
        ch_mask: u8,
        claimed_mask: u8,
        bank: &ExeWsBank,
        psg: &mut WsPsg,
    ) {
        let masked = (claimed_mask & ch_mask) != 0;
        let base = self.channels[slot].track_base;

        for _ in 0..256 {
            let pc = self.channels[slot].pc;
            let byte_off = base + usize::from(pc) * 2;
            let Some(&[op, arg]) = bank.song_blob.get(byte_off..byte_off + 2) else {
                self.stop_channel(slot, hw_ch, ch_mask, masked, psg);
                return;
            };
            self.channels[slot].pc = pc.wrapping_add(1);

            if op < 0xA0 {
                self.handle_note(slot, hw_ch, ch_mask, masked, op, arg, bank, psg);
                return;
            }

            if self.channels[slot].voice_hold != 0 && op != 0xA7 {
                self.channels[slot].voice_hold = 0;
            }

            match op {
                0xA0 => {
                    self.channels[slot].base_vol = arg;
                    if !masked {
                        self.channels[slot].cur_vol = 0;
                    }
                }
                0xA1 => {
                    self.channels[slot].sweep = arg;
                    if arg == 0 {
                        psg.sweep_step = 0;
                    }
                }
                0xA2 => {
                    if self.channels[slot].mode_flag != 0 && (hw_ch == 1 || hw_ch == 3) {
                        self.channels[slot].noise_tap = arg;
                    } else {
                        self.channels[slot].wave_id = arg;
                    }
                }
                0xA3 => {
                    if arg == 0xFE {
                        self.channels[slot].ch_vib &= 0x0F;
                    } else {
                        let delay = (arg & 0x0F) << 1;
                        self.channels[slot].vib_delay = delay;
                        self.channels[slot].vib_cnt = delay;
                        let vib_hi = arg.wrapping_add(0x10) & 0xF0;
                        self.channels[slot].ch_vib = (self.channels[slot].ch_vib & 0x0F) | vib_hi;
                    }
                }
                0xA4 => {
                    self.channels[slot].mode_flag = arg;
                }
                0xA5 => {
                    self.channels[slot].pan_clamp = arg;
                }
                0xA6 | 0xA8 | 0xAA => {
                    // 0xA6 = speaker shift, 0xA8 = env bank (only 1 bank exists in EXEWS), 0xAA = nop.
                }
                0xA7 => {
                    // Tie / sustain current note for `arg` steps.
                    self.channels[slot].duration = arg;
                    self.active_mask = (self.active_mask & !ch_mask) | ch_mask;
                    return;
                }
                0xA9 => match arg {
                    0xF0 => self.channels[slot].branch_var = self.channels[slot].branch_var.wrapping_add(1),
                    0xF1 => self.channels[slot].branch_var = self.channels[slot].branch_var.wrapping_sub(1),
                    0xFE | 0xFF => {
                        let idx = usize::from(self.channels[slot].branch_var);
                        let tbl_off = byte_off + 2 + idx * 2;
                        if let Some(bytes) = bank.song_blob.get(tbl_off..tbl_off + 2) {
                            self.channels[slot].pc = u16::from_le_bytes([bytes[0], bytes[1]]);
                        } else {
                            self.stop_channel(slot, hw_ch, ch_mask, masked, psg);
                            return;
                        }
                    }
                    _ => self.channels[slot].branch_var = arg,
                },
                0xAB => {
                    self.channels[slot].speed_scale = arg;
                    let speed = u16::from(self.channels[slot].speed_flags & 0x0F);
                    self.channels[slot].speed_acc = self.channels[slot].speed_acc.wrapping_add(speed * u16::from(arg));
                }
                0xAC => {
                    let cur = self.channels[slot].call_cnt;
                    if cur == 1 {
                        self.channels[slot].call_cnt = 0;
                        self.channels[slot].pc = self.channels[slot].pc.wrapping_add(1);
                    } else {
                        self.channels[slot].call_cnt = if cur == 0 { arg } else { cur - 1 };
                        self.channels[slot].call_ret = self.channels[slot].pc.wrapping_sub(1);
                        let Some(tgt) = bank.song_blob.get(byte_off + 2..byte_off + 4) else {
                            self.stop_channel(slot, hw_ch, ch_mask, masked, psg);
                            return;
                        };
                        self.channels[slot].pc = u16::from_le_bytes([tgt[0], tgt[1]]) >> 1;
                    }
                }
                0xAD => {
                    self.channels[slot].pc = self.channels[slot].call_ret;
                }
                0xAE => {
                    self.channels[slot].speed_flags = (self.channels[slot].speed_flags & !0x10) | (arg & 0x10);
                }
                0xAF => {
                    let speed = arg & 0x0F;
                    self.channels[slot].speed_flags = (self.channels[slot].speed_flags & 0xF0) | speed;
                    let scale = u16::from(self.channels[slot].speed_scale);
                    self.channels[slot].speed_acc = self.channels[slot].speed_acc.wrapping_add(u16::from(speed) * scale);
                }
                0xB0 => {
                    if (arg & 0xF0) == 0xF0 {
                        let lslot = usize::from(arg & 0x0F);
                        if let Some(&(_, target)) = self.channels[slot].loops.get(lslot) {
                            self.channels[slot].pc = target;
                        }
                    } else {
                        let lslot = usize::from(arg >> 4);
                        if let Some(entry) = self.channels[slot].loops.get_mut(lslot) {
                            entry.0 = arg & 0x0F;
                        }
                    }
                }
                0xB1..=0xBF => {
                    let n = op & 0x0F;
                    let lslot = usize::from(arg & 0x0F);
                    if let Some(entry) = self.channels[slot].loops.get_mut(lslot) {
                        if entry.0 == 0 {
                            entry.0 = n + 1;
                        }
                        entry.0 = entry.0.wrapping_sub(1);
                        if entry.0 != 0 {
                            self.channels[slot].pc = entry.1;
                        }
                    }
                }
                0xC0..=0xCF => {
                    self.channels[slot].env_id = (op & 0x0F) << 4;
                    self.channels[slot].env_len = arg;
                }
                0xD0..=0xDF => {
                    self.channels[slot].fade_steps = (op & 0x0F) as i8;
                    self.channels[slot].fade_reload = arg;
                    self.channels[slot].fade_cnt = arg;
                }
                0xE0..=0xEF => {
                    self.channels[slot].fade_steps = -((op & 0x0F) as i8);
                    self.channels[slot].fade_reload = arg;
                    self.channels[slot].fade_cnt = arg;
                }
                0xFD => {
                    let lslot = usize::from(arg & 0x0F);
                    if let Some(entry) = self.channels[slot].loops.get_mut(lslot) {
                        entry.1 = self.channels[slot].pc;
                    }
                }
                0xF0..=0xFC | 0xFE => {
                    // `3F408A`: no-op (`inc %bx; jmp loop`).
                }
                0xFF => {
                    self.stop_channel(slot, hw_ch, ch_mask, masked, psg);
                    return;
                }
                _ => {}
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_note(
        &mut self,
        slot: usize,
        hw_ch: usize,
        ch_mask: u8,
        masked: bool,
        note: u8,
        dur: u8,
        bank: &ExeWsBank,
        psg: &mut WsPsg,
    ) {
        if self.channels[slot].voice_hold != 0 {
            self.channels[slot].duration = dur;
            self.active_mask = (self.active_mask & !ch_mask) | ch_mask;
            return;
        }
        if self.channels[slot].mode_flag != 0 && hw_ch == 1 {
            // Ch 2 voice-mode wait (not used by any BGM).
            self.channels[slot].duration = dur;
            self.channels[slot].voice_hold = 1;
            self.active_mask = (self.active_mask & !ch_mask) | ch_mask;
            return;
        }

        self.channels[slot].duration = dur;
        if (note & 0x0F) >= 0x0C {
            // Rest (`3F3E2C`).
            self.channels[slot].base_pitch = 0;
            self.channels[slot].cur_vol = 0;
            return;
        }

        let idx = usize::from(note);
        let pitch = if (self.channels[slot].speed_flags & 0x10) != 0 {
            let p0 = bank.pitch_table.get(idx).copied().unwrap_or(0);
            let next_idx = if (note & 0x0F) >= 0x0B { idx + 5 } else { idx + 1 };
            let p1 = bank.pitch_table.get(next_idx).copied().unwrap_or(p0);
            p0.wrapping_add(p1).wrapping_shl(1)
        } else {
            bank.pitch_table.get(idx).copied().unwrap_or(0)
        };

        self.channels[slot].env_pos = 0;
        if masked {
            return;
        }

        // Lazy waveform upload into hardware wave RAM (`3F3EB3..3F3F1C`).
        let wave_id = self.channels[slot].wave_id;
        if self.hw_loaded_wave[hw_ch] != wave_id {
            self.hw_loaded_wave[hw_ch] = wave_id;
            if let Some(&wave) = bank.waveforms.get(usize::from(wave_id)) {
                psg.hw[hw_ch].wave = wave;
            }
        }

        // `3F3F7D`: latch initial volume from `base_vol` (`ror 4`).
        self.channels[slot].cur_vol = self.channels[slot].base_vol.rotate_right(4);

        // Write period register (`3F3F86..3F3FA2`).
        psg.hw[hw_ch].period = pitch & 0x07FF;
        self.channels[slot].base_pitch = pitch;

        // Channel 3 sweep (`3F3FDC..3F3FFA`).
        if hw_ch == 2 {
            let sw = self.channels[slot].sweep;
            if sw == 0 {
                psg.sweep_step = 0;
            } else {
                psg.sweep_time = sw >> 4;
                let sidx = usize::from((sw & 0x0F).saturating_sub(1));
                psg.sweep_step = bank.sweep_table.get(sidx).copied().unwrap_or(0);
            }
        }

        // Enable channel in `0x0181` (`3F3FAA..3F3FB8`).
        self.active_mask = (self.active_mask & !ch_mask) | ch_mask;

        // Channel 4 noise mode (`3F3FB9..3F3FDA`).
        if hw_ch == 3 {
            if self.channels[slot].mode_flag != 0 {
                psg.noise_tap = self.channels[slot].noise_tap & 0x07;
                // `or $0x18, %al; out %al, $0x8E`: enables and resets 15-bit LFSR.
                psg.lfsr = 0;
                psg.ch4_noise_enable = true;
            } else {
                psg.ch4_noise_enable = false;
            }
        }
    }

    fn stop_channel(&mut self, slot: usize, hw_ch: usize, ch_mask: u8, masked: bool, psg: &mut WsPsg) {
        self.channels[slot].pc = 0xFFFF;
        if !masked {
            self.active_mask &= !ch_mask;
            psg.ch_enable &= !(1u8 << hw_ch);
        }
    }
}

/// Evaluate the Bandai volume envelope (`3F3C5B..3F3CC6`).
#[inline]
fn eval_envelope(bank: &ExeWsBank, env_id: u8, env_len: u8, env_pos: u8, base_vol: u8) -> u8 {
    let mut al = env_pos;
    let mut step = 0u8;
    for _ in 0..4 {
        al = al.wrapping_add(al);
        let bit = if al >= env_len {
            al = al.wrapping_sub(env_len);
            1
        } else {
            0
        };
        step = (step << 1) | bit;
    }
    let idx = usize::from((env_id | step).wrapping_sub(0x10));
    let env_byte = bank.volume_envelopes.get(idx).copied().unwrap_or(0);
    let scale_idx = usize::from((env_byte & 0xF0) | (base_vol & 0x0F));
    bank.vol_scale_table[scale_idx]
}

/// Apply stereo pan clamp (`+0x12`) and volume scale (`+0x2D`) (`3F3CDE..3F3D3E`).
#[inline]
fn compute_stereo_vol(cur_vol: u8, pan_clamp: u8, vol_scale: u8) -> (u8, u8) {
    let mut vl = (cur_vol >> 4).min(pan_clamp >> 4);
    let mut vr = (cur_vol >> 4).min(pan_clamp & 0x0F);
    if vol_scale != 0x10 {
        let scale_nibble = |v: u8| -> u8 {
            let scaled = (u16::from(v) + 1) * u16::from(vol_scale) / 16;
            if scaled == 0 { 0 } else { (scaled - 1) as u8 }
        };
        vl = scale_nibble(vl);
        vr = scale_nibble(vr);
    }
    (vl.min(15), vr.min(15))
}
