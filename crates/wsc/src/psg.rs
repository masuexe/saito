//! Shared WonderSwan 4-channel wavetable/noise/sweep PSG hardware synthesizer.
//!
//! Renders cycle-averaged (box-filtered) stereo `f32` audio at [`crate::OUT_RATE`] (`32768 Hz`)
//! from WonderSwan's `3.072 MHz` master audio clock (`93.75` exact clocks per output sample).

use crate::OUT_RATE;

/// WonderSwan master audio clock (Hz).
pub(crate) const WS_CLOCK: f64 = 3_072_000.0;
/// WonderSwan master clocks per 32768 Hz output sample (`3_072_000 / 32_768 = 93.75` exact).
const WS_CYCLES_PER_SAMPLE: f64 = WS_CLOCK / OUT_RATE as f64;
/// WonderSwan Line-0 / VBlank frame interrupt rate (Hz): `3_072_000 / (159 * 256) ≈ 75.471698 Hz`.
pub(crate) const DRIVER_TICK_RATE: f64 = WS_CLOCK / (159.0 * 256.0);
/// Driver ticks per output sample at normal tempo (`0x100`).
pub(crate) const DRIVER_TICKS_PER_SAMPLE: f64 = DRIVER_TICK_RATE / OUT_RATE as f64;

/// WonderSwan Channel 4 15-bit LFSR feedback tap bit indices for modes `0..=7`.
const NOISE_TAPS: [u8; 8] = [14, 10, 13, 4, 8, 6, 9, 11];

/// First-order DC blocker pole (~20 Hz cutoff at 32768 Hz), modeling WonderSwan's AC-coupled output.
const DC_BLOCK_R: f32 = 0.996;

/// One WonderSwan hardware PSG channel (`0..4`).
#[derive(Clone, Debug)]
pub(crate) struct HwChannel {
    pub wave: [u8; 16],
    /// 11-bit hardware period register (`0..=2047`).
    pub period: u16,
    /// Left volume (`0..=15`) from high nibble of port `0x88 + ch`.
    pub vol_l: u8,
    /// Right volume (`0..=15`) from low nibble of port `0x88 + ch`.
    pub vol_r: u8,
    /// Current 32-sample wavetable index (`0..32`).
    sample_idx: u8,
    /// Remaining WonderSwan master clocks until the next sample/LFSR step.
    clock_rem: f64,
}

impl Default for HwChannel {
    fn default() -> Self {
        Self {
            wave: [0; 16],
            period: 0,
            vol_l: 0,
            vol_r: 0,
            sample_idx: 0,
            clock_rem: 0.0,
        }
    }
}

/// Cycle-averaged WonderSwan 4-channel PSG hardware state.
#[derive(Clone, Debug)]
pub(crate) struct WsPsg {
    pub hw: [HwChannel; 4],
    /// Port `0x90` bits `0..=3`: per-channel output enable mask.
    pub ch_enable: u8,
    /// Port `0x90` bit 6: Channel 3 hardware sweep enable.
    pub ch3_sweep_enable: bool,
    /// Port `0x90` bit 7: Channel 4 noise mode enable.
    pub ch4_noise_enable: bool,
    /// Port `0x8C`: signed sweep step added to Ch 3 period.
    pub sweep_step: i8,
    /// Port `0x8D`: sweep step interval (`(sweep_time + 1) * 8192` master clocks).
    pub sweep_time: u8,
    /// Remaining master clocks until next Ch 3 hardware sweep step.
    sweep_rem: f64,
    /// Port `0x8E` bits `0..=2`: LFSR tap index (`0..=7`).
    pub noise_tap: u8,
    /// Channel 4 15-bit LFSR shift register.
    pub lfsr: u16,
    /// First-order stereo DC blocker state `(prev_in, prev_out)` per side.
    dc_in: [f32; 2],
    dc_out: [f32; 2],
}

impl Default for WsPsg {
    fn default() -> Self {
        Self {
            hw: std::array::from_fn(|_| HwChannel::default()),
            ch_enable: 0x0F,
            ch3_sweep_enable: false,
            ch4_noise_enable: false,
            sweep_step: 0,
            sweep_time: 0,
            sweep_rem: 0.0,
            noise_tap: 0,
            lfsr: 0,
            dc_in: [0.0; 2],
            dc_out: [0.0; 2],
        }
    }
}

impl WsPsg {
    pub fn reset(&mut self, default_wave: [u8; 16], ch_enable: u8) {
        for ch in &mut self.hw {
            *ch = HwChannel { wave: default_wave, ..HwChannel::default() };
        }
        self.ch_enable = ch_enable & 0x0F;
        self.ch3_sweep_enable = false;
        self.ch4_noise_enable = false;
        self.sweep_step = 0;
        self.sweep_time = 0;
        self.sweep_rem = 0.0;
        self.noise_tap = 0;
        self.lfsr = 0;
    }

    /// Render one stereo `32768 Hz` sample, applying `pitch_scale` to tonal voices and `gain` to output.
    pub fn render_sample(&mut self, pitch_scale: f64, gain: f32) -> [f32; 2] {
        // Step Channel 3 hardware frequency sweep when enabled (`SND_CTRL` bit 6 and `sweep_step != 0`).
        if self.ch3_sweep_enable && self.sweep_step != 0 && (self.ch_enable & 0x04 != 0) {
            let period_clocks = f64::from(u32::from(self.sweep_time & 0x1F) + 1) * 8192.0;
            self.sweep_rem -= WS_CYCLES_PER_SAMPLE;
            while self.sweep_rem <= 0.0 {
                self.sweep_rem += period_clocks;
                let next = self.hw[2].period.wrapping_add_signed(i16::from(self.sweep_step)) & 0x07FF;
                self.hw[2].period = next;
            }
        }

        let mut sum_l = 0.0f32;
        let mut sum_r = 0.0f32;
        for ch_idx in 0..4 {
            let enabled = (self.ch_enable & (1 << ch_idx)) != 0;
            let is_noise = ch_idx == 3 && self.ch4_noise_enable;
            let (avg, vl, vr) = self.sample_hw_channel(ch_idx, is_noise, pitch_scale);
            // Hardware channel output is unsigned 4-bit sample (0..15) * 4-bit volume (0..15) -> 0..225.
            // Center each active channel around 7.5 before summing so silent channels contribute 0
            // and unmuted channels stay smooth; DC blocker removes any residual asymmetric wave DC.
            if enabled && (vl != 0 || vr != 0) {
                let centered = (avg - 7.5) / (7.5 * 15.0 * 4.0);
                sum_l += centered * f32::from(vl);
                sum_r += centered * f32::from(vr);
            }
        }

        let l = self.dc_block(0, sum_l) * gain;
        let r = self.dc_block(1, sum_r) * gain;
        [l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0)]
    }

    #[inline]
    fn dc_block(&mut self, side: usize, x: f32) -> f32 {
        let y = x - self.dc_in[side] + DC_BLOCK_R * self.dc_out[side];
        self.dc_in[side] = x;
        self.dc_out[side] = y;
        y
    }

    /// Cycle-averaged (box-filtered) sample of hardware channel `ch_idx` over one 32768 Hz period (`93.75` clocks).
    fn sample_hw_channel(&mut self, ch_idx: usize, is_noise: bool, pitch_scale: f64) -> (f32, u8, u8) {
        let vl = self.hw[ch_idx].vol_l;
        let vr = self.hw[ch_idx].vol_r;
        let period_div = f64::from(2048u16.saturating_sub(self.hw[ch_idx].period & 0x07FF).max(1));
        // Keep Channel 4 white noise unshifted under Pinch so drums stay crisp while tonal voices shift.
        let step_clocks = if is_noise { period_div } else { (period_div / pitch_scale).max(1.0) };

        let mut remaining = WS_CYCLES_PER_SAMPLE;
        let mut accum = 0.0f64;

        while remaining > 0.0 {
            let cur_val = if is_noise {
                if self.lfsr & 1 != 0 { 15.0 } else { 0.0 }
            } else {
                let idx = usize::from(self.hw[ch_idx].sample_idx & 31);
                let byte = self.hw[ch_idx].wave[idx >> 1];
                let nibble = if idx & 1 == 0 { byte & 0x0F } else { byte >> 4 };
                f64::from(nibble)
            };

            let to_next = self.hw[ch_idx].clock_rem;
            if to_next <= 0.0 {
                if is_noise {
                    self.clock_lfsr();
                } else {
                    self.hw[ch_idx].sample_idx = (self.hw[ch_idx].sample_idx + 1) & 31;
                }
                self.hw[ch_idx].clock_rem += step_clocks;
                continue;
            }

            let dt = remaining.min(to_next);
            accum += cur_val * dt;
            remaining -= dt;
            self.hw[ch_idx].clock_rem -= dt;

            if self.hw[ch_idx].clock_rem <= 1e-9 {
                if is_noise {
                    self.clock_lfsr();
                } else {
                    self.hw[ch_idx].sample_idx = (self.hw[ch_idx].sample_idx + 1) & 31;
                }
                self.hw[ch_idx].clock_rem += step_clocks;
            }
        }

        ((accum / WS_CYCLES_PER_SAMPLE) as f32, vl, vr)
    }

    #[inline]
    fn clock_lfsr(&mut self) {
        let tap = NOISE_TAPS[(self.noise_tap & 7) as usize];
        let feedback = (1 ^ (self.lfsr >> 7) ^ (self.lfsr >> tap)) & 1;
        self.lfsr = ((self.lfsr << 1) | feedback) & 0x7FFF;
    }
}
