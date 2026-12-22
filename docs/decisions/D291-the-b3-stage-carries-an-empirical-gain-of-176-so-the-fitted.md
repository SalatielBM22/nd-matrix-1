### D291. The B3 stage carries an empirical gain of 1.76 so the fitted output level `K` stays valid; the drawbar move reaches the machine

- **Status:** proposed 2026-12-05; item 1 (`STAGE_FIT`) superseded by [D1182](D1182-b3-stage-tables-use-the-firmware-key-down-gain.md)
- **Decided by:** task brief of the coordinating session (close the stage RMS gap, no default flip); the repo owner reviews.
- **Context:** D288's stage plays the oracle level; the legacy tail path is 1.76 times (+4.9 dB) hotter on single keys, and `K` was fitted with the tail, so the `organ_b3` clip read -7.6 dB (tail -0.7 dB).
- **Decision:** (1) `STAGE_FIT = 1.76` multiplies the layer output of the stage (`b3_fw_stage.rs`, EMPIRICAL from four line ratios, test `the_layer_stage_sits_at_the_tail_level_within_one_db`); the stage itself (`B3BassStage`, the lines test) stays oracle exact. (2) `B3BassStage::set_b3_drawbars` replays held keys into the machine on a drawbar change (a bug of D288). (3) The L2 block of the ARM boot is a waveform table, not code ([b3-stage-fw](../research/b3-stage-fw.md) s5): the Leslie install is not in it.
- **Why:** the hardware level is the only anchor; refitting `K` per source would move Pipe and Vox. The clip RMS gap becomes -2.8 dB; the score does not improve (9.04 against 7.57, darker spectrum), so no default flip.
- **Alternatives:** refit `K` for the stage (rejected: one constant per source, would move the tail path); no gain (the clip stays 7.6 dB under).
- **Impact:** `organ/b3_fw_stage.rs`, `b3_bass_stage.rs`, `b3_fw_keys.rs`, tests, [b3-stage-fw](../research/b3-stage-fw.md), [emu_vs_hw_b3_stage.json](../research/data/emu_vs_hw_b3_stage.json).
