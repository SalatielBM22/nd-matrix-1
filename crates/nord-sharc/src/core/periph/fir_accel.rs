//! ADSP-2157x SHARC+ FIR Accelerator (`FIR0`, `DM(0x310C_3000..=0x310C_3070)`).
//!
//! PNO core 1 uses four chained 13-word FIR TCBs (`0xE31E6..0xE31FF`, `0xE35DE..0xE35F7`) to
//! compute the 370-tap tail of the 402-tap Leslie cabinet IR (`0x96634..0x967A5` right,
//! `0x967FE..0x9696F` left) every 8 passes (`WINDOW = 16` samples = 8 passes x 2 frames),
//! while software (`0x1237F8`) computes the newest 32 taps (`0x967A6..0x967C5` /
//! `0x96970..0x9698F`) and adds `c[-8] - 32` (`c[-8]` = `OIFIR` saved back by the accelerator).
//!
//! Provenance (`ADSP-21571-registers.xml` CCES 2.12.1 + PNO core 1 disassembly):
//!
//! | Fact | Tag |
//! |---|---|
//! | `FIR0_CTL1` (`0x310C_3000`: `EN` bit 0, `CH` bits 1..=5, `DMAEN` bit 8), `FIR0_DMASTAT` (`0x310C_3004`), `FIR0_CHNPTR` (`0x310C_3070`), `FIR0_CTL2` (`TAPLEN` bits 0..=11, `WINDOW` bits 14..=23) | VERIFIED (CCES 2.12.1 `ADSP-21571-registers.xml`) |
//! | Init at `0x12105B..0x12105E` writes `DM(0x310C_3070) = 0x0A0E_31F2`; every 8th pass (`0x12112C..0x121168`) writes `0x7` (`DMAEN=0`), copies `DM(0xE31F1/ED)` & `DM(0xE35E9/E5)` minus `0x0A00_0000` into `c[-10]/c[-8]`, then writes `0x107` (`EN|CH=3|DMAEN`) | VERIFIED (`sharc-disasm` on `PNO/core1_sram.bin`) |
//! | 13-word TCB word order (`CP, CC, CM, CI, OB, OL, OM, OI, IB, IL, IM, II, CTL2` at `top-12..=top`) and index save-back (`INIDX`, `OUTIDX`) | VERIFIED (TCB values in `PNO/core1_sram.bin` + `ADSP-21571-registers.xml` MMR offsets `0x310C_3070..=0x310C_3040`) |
//!
//! Opt-in (`Core::enable_fir_accel`, `sharc-sys --fir-accel`, `NS4_LLE_FIR_ACCEL=1`); off by default.

use super::Bus;

/// VERIFIED (`ADSP-21571-registers.xml`): `FIR0_CTL1` (`EN` @ 0, `CH` @ 1..=5, `DMAEN` @ 8).
pub const CTL1: u32 = 0x310C_3000;
/// VERIFIED (`ADSP-21571-registers.xml`): `FIR0_DMASTAT` (`ACDONE` @ 6).
pub const DMASTAT: u32 = 0x310C_3004;
/// VERIFIED (`ADSP-21571-registers.xml`): `FIR0_CHNPTR` (chain pointer to top word of TCB).
pub const CHNPTR: u32 = 0x310C_3070;

/// VERIFIED (PNO core 1 TCBs): DMA view tag of internal L1 DM words (`0x0A00_0000 + dm`).
pub const DMA_BASE: u32 = 0x0A00_0000;
const DMA_TAG_MASK: u32 = 0xFF00_0000;
const DMA_WORD_MASK: u32 = 0x00FF_FFFF;
const CTL1_EN: u32 = 1 << 0;
const CTL1_DMAEN: u32 = 1 << 8;
const DMASTAT_ACDONE: u32 = 1 << 6;
const MAX_TAPS: u32 = 4096;
const MAX_WINDOW: u32 = 1024;
const TCB_WORDS: u32 = 13;

/// SHARC+ FIR0 accelerator model with chained TCB execution and index save-back.
#[derive(Debug, Default)]
pub struct FirAccel {
    ctl1: u32,
    chnptr: u32,
    /// Number of chain runs triggered on rising `DMAEN` with `EN` set.
    pub runs: u32,
    /// Total scalar output samples written across all TCB runs.
    pub outputs: u64,
}

impl FirAccel {
    /// Whether `addr` is one of the modelled `FIR0` MMRs.
    pub fn contains(addr: u32) -> bool {
        matches!(addr, CTL1 | DMASTAT | CHNPTR)
    }

    /// Reads `FIR0_CTL1`, `FIR0_DMASTAT` (reports `ACDONE`), or `FIR0_CHNPTR`.
    pub fn read(&self, addr: u32) -> u32 {
        match addr {
            CTL1 => self.ctl1,
            DMASTAT => DMASTAT_ACDONE,
            CHNPTR => self.chnptr,
            _ => 0,
        }
    }

    /// Writes `FIR0_CHNPTR` or `FIR0_CTL1`; a rising `DMAEN` edge with `EN` set runs the chain.
    pub fn write(&mut self, addr: u32, v: u32, bus: &mut dyn Bus) {
        match addr {
            CHNPTR => self.chnptr = v,
            CTL1 => {
                let prev_dma = (self.ctl1 & CTL1_DMAEN) != 0;
                self.ctl1 = v;
                let en = (v & CTL1_EN) != 0;
                let dma_en = (v & CTL1_DMAEN) != 0;
                if en && dma_en && !prev_dma {
                    let channels = ((v >> 1) & 0x1F) + 1;
                    self.run_chain(channels, bus);
                }
            }
            _ => {}
        }
    }

    fn run_chain(&mut self, channels: u32, bus: &mut dyn Bus) {
        self.runs += 1;
        for _ in 0..channels {
            let Some(next_cp) = self.run_tcb(bus) else {
                break;
            };
            self.chnptr = next_cp;
        }
    }

    fn run_tcb(&mut self, bus: &mut dyn Bus) -> Option<u32> {
        if (self.chnptr & DMA_TAG_MASK) != DMA_BASE {
            return None;
        }
        let top = self.chnptr & DMA_WORD_MASK;
        if top < TCB_WORDS - 1 {
            return None;
        }
        let base = top - (TCB_WORDS - 1);
        let w: [u32; 13] = std::array::from_fn(|k| bus.read32(base + k as u32));
        let [next_cp, _coef_cnt, coef_mod, coef_idx, out_base, out_cnt, out_mod, out_idx, in_base, in_cnt, in_mod, in_idx, ctl2] =
            w;
        if !in_dma_view(coef_idx)
            || !in_dma_view(out_base)
            || !in_dma_view(out_idx)
            || !in_dma_view(in_base)
            || !in_dma_view(in_idx)
        {
            return None;
        }
        let taps = (ctl2 & 0x0FFF) + 1;
        let window = ((ctl2 >> 14) & 0x03FF) + 1;
        if in_cnt == 0 || out_cnt == 0 || taps > MAX_TAPS || window > MAX_WINDOW {
            return None;
        }
        let c_idx = coef_idx & DMA_WORD_MASK;
        let c_mod = (coef_mod as i16) as i32;
        let o_base = out_base & DMA_WORD_MASK;
        let o_idx = out_idx & DMA_WORD_MASK;
        let o_mod = (out_mod as i16) as i32;
        let i_base = in_base & DMA_WORD_MASK;
        let i_idx = in_idx & DMA_WORD_MASK;
        let i_mod = (in_mod as i16) as i32;

        for out_w in 0..window {
            let mut acc = 0.0_f64;
            let w_off = (out_w as i64) * (i_mod as i64);
            for k in 0..taps {
                let x_addr = circ(i_base, in_cnt, i_idx, w_off + (k as i64) * (i_mod as i64));
                let c_addr = (c_idx as i64 + (k as i64) * (c_mod as i64)) as u32;
                let x = f32::from_bits(bus.read32(x_addr));
                let c = f32::from_bits(bus.read32(c_addr));
                acc += f64::from(x) * f64::from(c);
            }
            let y_addr = circ(o_base, out_cnt, o_idx, (out_w as i64) * (o_mod as i64));
            bus.write32(y_addr, (acc as f32).to_bits());
        }

        // Save back updated input and output index words in DMA view.
        let new_in = circ(i_base, in_cnt, i_idx, (window as i64) * (i_mod as i64));
        let new_out = circ(o_base, out_cnt, o_idx, (window as i64) * (o_mod as i64));
        bus.write32(base + 11, DMA_BASE | new_in);
        bus.write32(base + 7, DMA_BASE | new_out);
        self.outputs += u64::from(window);
        Some(next_cp)
    }
}

#[inline]
fn in_dma_view(addr: u32) -> bool {
    (addr & DMA_TAG_MASK) == DMA_BASE
}

#[inline]
fn circ(base: u32, len: u32, idx: u32, delta: i64) -> u32 {
    let off = ((idx as i64 - base as i64 + delta).rem_euclid(len as i64)) as u32;
    base + off
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Mem(BTreeMap<u32, u32>);

    impl Bus for Mem {
        fn read32(&mut self, a: u32) -> u32 {
            self.0.get(&a).copied().unwrap_or(0)
        }
        fn write32(&mut self, a: u32, v: u32) {
            self.0.insert(a, v);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn write_tcb(
        m: &mut Mem,
        base: u32,
        next_cp: u32,
        taps: u32,
        coef_idx: u32,
        out_base: u32,
        out_cnt: u32,
        out_idx: u32,
        in_base: u32,
        in_cnt: u32,
        in_idx: u32,
        window: u32,
    ) {
        let ctl2 = ((window - 1) << 14) | (taps - 1);
        let words = [
            next_cp,
            taps,
            1,
            DMA_BASE | coef_idx,
            DMA_BASE | out_base,
            out_cnt,
            2,
            DMA_BASE | out_idx,
            DMA_BASE | in_base,
            in_cnt,
            2,
            DMA_BASE | in_idx,
            ctl2,
        ];
        for (k, w) in words.into_iter().enumerate() {
            m.write32(base + k as u32, w);
        }
    }

    #[test]
    fn ctl1_rising_dmaen_executes_chained_tcbs_and_saves_back_indices() {
        let mut m = Mem::default();
        // 2-channel interleaved ring: 2 TCBs chained back to TCB0 (mirrors PNO1 L/R layout)
        let (tcb0, tcb1) = (0xE_31E6, 0xE_31F3);
        let (tcb0_top, tcb1_top) = (tcb0 + 12, tcb1 + 12);
        write_tcb(
            &mut m,
            tcb0,
            DMA_BASE | tcb1_top,
            3,
            0x9_6600,
            0xE_31A6,
            8,
            0xE_31A6,
            0xE_2E08,
            10,
            0xE_2E0E, // start near end to test circular wrap
            2,
        );
        write_tcb(
            &mut m,
            tcb1,
            DMA_BASE | tcb0_top,
            3,
            0x9_6610,
            0xE_31A6,
            8,
            0xE_31A7,
            0xE_2E08,
            10,
            0xE_2E0F,
            2,
        );
        // Coeffs: ch0=[1, 2, 3], ch1=[0.5, -1, 2]
        for (k, c) in [1.0f32, 2.0, 3.0].into_iter().enumerate() {
            m.write32(0x9_6600 + k as u32, c.to_bits());
        }
        for (k, c) in [0.5f32, -1.0, 2.0].into_iter().enumerate() {
            m.write32(0x9_6610 + k as u32, c.to_bits());
        }
        // Interleaved input samples x_even=[1,2,3,4,5], x_odd=[10,20,30,40,50]
        for s in 0..5u32 {
            m.write32(0xE_2E08 + 2 * s, ((s + 1) as f32).to_bits());
            m.write32(0xE_2E08 + 2 * s + 1, (((s + 1) * 10) as f32).to_bits());
        }

        let mut fir = FirAccel::default();
        fir.write(CHNPTR, DMA_BASE | tcb0_top, &mut m);
        // CH = 1 -> 2 channels; DMAEN=0 does not run
        fir.write(CTL1, 0x3, &mut m);
        assert_eq!((fir.runs, fir.outputs), (0, 0));
        // Rising DMAEN executes both TCBs
        fir.write(CTL1, 0x103, &mut m);
        assert_eq!((fir.runs, fir.outputs), (1, 4));
        assert_eq!(fir.read(CHNPTR), DMA_BASE | tcb0_top);
        assert_eq!(fir.read(DMASTAT), DMASTAT_ACDONE);

        // Ch0: idx=0xE2E0E (sample 3): w=0 -> x[3,4,0]=[4,5,1] . [1,2,3] = 4+10+3 = 17
        //      w=1 -> x[4,0,1]=[5,1,2] . [1,2,3] = 5+2+6 = 13
        assert_eq!(f32::from_bits(m.read32(0xE_31A6)), 17.0);
        assert_eq!(f32::from_bits(m.read32(0xE_31A8)), 13.0);
        // Ch1: idx=0xE2E0F (sample 3): w=0 -> [40,50,10] . [0.5,-1,2] = 20-50+20 = -10
        //      w=1 -> [50,10,20] . [0.5,-1,2] = 25-10+40 = 55
        assert_eq!(f32::from_bits(m.read32(0xE_31A7)), -10.0);
        assert_eq!(f32::from_bits(m.read32(0xE_31A9)), 55.0);

        // Save-back indices advanced by window*2 = 4 words with wrap
        assert_eq!(m.read32(tcb0 + 11), DMA_BASE | 0xE_2E08);
        assert_eq!(m.read32(tcb0 + 7), DMA_BASE | 0xE_31AA);
        assert_eq!(m.read32(tcb1 + 11), DMA_BASE | 0xE_2E09);
        assert_eq!(m.read32(tcb1 + 7), DMA_BASE | 0xE_31AB);

        // Re-writing 0x103 without dropping DMAEN does not re-trigger
        fir.write(CTL1, 0x103, &mut m);
        assert_eq!(fir.runs, 1);
    }

    #[test]
    fn disabled_or_malformed_tcb_moves_nothing() {
        let mut m = Mem::default();
        let mut fir = FirAccel::default();
        assert!(FirAccel::contains(CTL1) && FirAccel::contains(CHNPTR));
        assert!(!FirAccel::contains(CTL1 + 8));
        fir.write(CHNPTR, 0x1234, &mut m); // missing DMA_BASE tag
        fir.write(CTL1, 0x107, &mut m);
        assert_eq!((fir.runs, fir.outputs), (1, 0));
        fir.write(CTL1, 0x100, &mut m); // EN=0
        assert_eq!(fir.runs, 1);
    }
}
