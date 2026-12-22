### D1215. A-Pan, Tremolo and Mod 2 get the firmware call rate, opt-in (`--fx-mod-call-rate`)

- **Status:** proposed 2026-12-22
- **Decided by:** task of the coordinating session (match the firmware, always opt-in); the repo owner reviews and decides a default flip.
- **Context:** the firmware calls these routines once per DSP pass, 21,701 times a second, on 2 frames of 43,402.34 Hz (synth units: 4 frames at twice that rate). The port calls them once per 4 frames. One call advances an LFO by the rate word at any block count, so the port's LFOs run at half speed ([fx-mod-call-rate](../research/fx-mod-call-rate.md)).
- **Decision:** `FirmwareFx::mod_call_rate` (default off, not in `ALL`) makes the four stage adapters call once per 2 frames.
- **Why:** it is what the firmware does, and the 2 frame port nulls the oracle at block count 1 as deeply as the 4 frame port at count 2. It also corrects the per call smoothers and the SPIN acceleration, which a change of the increment alone would not.
- **Alternatives:** double the phase increments (rejected: leaves smoothers and acceleration at half speed); flip the default (rejected here: no default change without the owner, and no hardware recording of a rate was compared).
- **Impact:** `crates/nord-core/src/fx/{fw_call,fw_mod1,fw_mod2,fw_mod2_law_stage,fw_vibe_stage,modulation,firmware_fx,firmware_fx_ports}.rs`, `render_opts.rs`, `tools/fx_mod_call_rate.py`, [effects-and-routing](../specs/effects-and-routing.md). With the switch on, stage latency is 2 frames instead of 4 and the three kinds of effect sound twice as fast at the same knob value. Default renders are unchanged.
