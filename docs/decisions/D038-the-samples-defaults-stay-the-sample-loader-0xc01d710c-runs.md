### D38. The SAMPLES defaults stay; the sample loader `0xC01D710C` runs but the voice update is not reached

- **Status:** accepted 2026-11-14
- **Decided by:** Yuri Olive (PR for `feat/arm-sample-loader`; evidence [synth-sample-kernel-rule](../research/synth-sample-kernel-rule.md) section 11)
- **Context:** D37 found that the FAT library loader never binds an `.nsmp4`. The task was to decode the real sample loader, serve it a local sample, and capture the voice key write `0x9243B + 0x38 k`, the DSP reader of the pair-block word `0x9219E + 0x20`, and the record fields `+0x0A`, `+0x0C .. +0x0F`, `+0x13`.
- **Decision:** No default flips. The sample loader is `0xC01D710C`; `arm_sample_probe.serve_sample` / `load_sample` run it to status 0 ("Sample is ok") on a real `.nsmp4` from the local backup, and `bind_layer` fills the layer slot list. A SAMPLES note-on then passes the sample check and posts the voice event, but the voice update `0xC01E00AC` was not reached (ring consumer not run; a direct call spins in unregistered voice groups). `--sample-kernel key` and `--sample-pitch fw` stay opt-in.
- **Why:** D22 needs the key write and the step join from a run; neither was captured, so the kernel key (with or without transposition) and the scale of the firmware pitch word stay structural / law-only.
- **Alternatives:** Flip on the structural evidence (rejected, as in D35 and D37); forge the voice groups (rejected without a decoded registration path).
- **Impact:** None on renders or `render_hash`; the probe tool and its tests gain the loader driver.
