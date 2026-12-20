"""The census lane table: one factory program per engine lane, with provenance tags."""

#: Chips whose own WAV is compared against the native render, by scenario (the lane before FX).
LANE_CHIP = {"pno-key": "pno1", "smp-key": "smp", "sy-key": "sy"}

#: Opt-in stand-ins for the organ lanes (`organ-level-per-engine.md` Reproduce, `lle-amp-stage.md`).
ROUTE_ENV = {
    "NS4_LLE_FIR_ACCEL": "1",
    "NS4_LLE_CORE_ALIAS": "pno1:pno2",
    "NS4_LLE_STRIP_TX": "pno2:c0000:fx1:2",
    "NS4_LLE_FX_INSTALL": "1000,25",
}

#: One factory program per lane. `f0` is the 16' (organ) or the key's fundamental, Hz.
#:
#: Provenance of the table (`.agents/rules/provenance-in-code.md`):
#: - `entry`: VERIFIED. Each path is a factory program in `Nord Stage 4 Factory Restore RevK
#:   v1.66.ns4b`; `ns4 render-patch "<entry>" --backup <bk>` rendered all 11 on 2026-12-20
#:   (`docs/research/lle-parity-census.md` s2). The program picks which lane sounds (engine
#:   type); the choice of these 11 names is ASSUMED to be representative (one per lane,
#:   chosen by name and engine); confirm by repeating the census on a second program per lane.
#: - `scenario`: VERIFIED. `pno-key`, `smp-key` and `sy-key` are the `lle_golden` scenarios
#:   that load the organ, piano and sample EEPROM and chip images (`docs/research/golden-audio.md`
#:   s1, s17, s24); `LANE_CHIP` names the chip each one is compared at. Synth programs run on
#:   `pno-key` because the synth voice is a PNO-core job (`arm-dsp-live-link-synth.md`).
#: - `ticks`: EMPIRICAL. 12,000 ticks (0.5 s) is long enough for the ARM to boot, the note
#:   (on at 1/8, off at 5/8 of the run) to reach the 0.0875 s held window of
#:   `compare_core_lle.py` and the first sound to appear (organ `first=2714` frames); the piano
#:   needs the SMP bus tap and 6,000 ticks reproduce its pin. Checked only by the runs of
#:   2026-12-20; a longer run could change a lane that starts late (the silent ones).
#: - `f0`: note 60 is 261.6256 Hz = 440 * 2^(-9/12), VERIFIED by arithmetic and by the
#:   golden note script (note 60). B3 uses 130.8128 Hz, the 16' drawbar an octave below,
#:   ASSUMED (the B3 program's drawbar set was not decoded for this census); it only feeds
#:   the harmonic table of `compare_core_lle.compare` (`--f0`), which `compare_files` does not
#:   keep, so a wrong `f0` cannot change the dB gaps or bands in the table. Confirm by
#:   decoding the B3 drawbars of `B3 Old Forest.ns4p`.
LANES = [
    dict(
        id="organ_b3",
        engine="organ B3",
        entry="Program/Bank A/B3 Old Forest.ns4p",
        scenario="pno-key",
        ticks=12000,
        f0=130.8128,
    ),
    dict(
        id="organ_vox",
        engine="organ Vox",
        entry="Program/Bank A/Vintage Vox J3.ns4p",
        scenario="pno-key",
        ticks=12000,
        f0=261.6256,
    ),
    dict(
        id="organ_farfisa",
        engine="organ Farfisa",
        entry="Program/Bank C/Farfisa II.ns4p",
        scenario="pno-key",
        ticks=12000,
        f0=261.6256,
    ),
    dict(
        id="organ_pipe",
        engine="organ Pipe",
        entry="Program/Bank B/Cathedral Pipes.ns4p",
        scenario="pno-key",
        ticks=12000,
        f0=261.6256,
    ),
    dict(
        id="piano",
        engine="piano (SMP)",
        entry="Program/Bank A/Astoria Grand.ns4p",
        scenario="smp-key",
        ticks=6000,
        f0=261.6256,
    ),
    dict(
        id="synth_smooth",
        engine="synth",
        entry="Program/Bank A/Smooth Lead.ns4p",
        scenario="pno-key",
        ticks=12000,
        f0=261.6256,
    ),
    dict(
        id="synth_dance",
        engine="synth",
        entry="Program/Bank C/Dance Lead.ns4p",
        scenario="pno-key",
        ticks=12000,
        f0=261.6256,
    ),
    dict(
        id="synth_boxxx",
        engine="synth",
        entry="Program/Bank A/Boxxx.ns4p",
        scenario="pno-key",
        ticks=12000,
        f0=261.6256,
    ),
    dict(
        id="sample_a",
        engine="sample layer A",
        entry="Program/Bank A/Acoustic Guitar.ns4p",
        scenario="sy-key",
        ticks=12000,
        f0=261.6256,
    ),
    dict(
        id="sample_b",
        engine="sample layer B",
        entry="Program/Bank F/Glass Pad.ns4p",
        scenario="sy-key",
        ticks=12000,
        f0=261.6256,
    ),
    dict(
        id="sample_bc",
        engine="sample layers B, C",
        entry="Program/Bank C/Hangar Choir.ns4p",
        scenario="sy-key",
        ticks=12000,
        f0=261.6256,
    ),
]
