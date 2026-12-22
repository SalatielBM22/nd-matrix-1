### D97a. The windowed app starts with the Synth SUSTPED option on (issue #678)

- **Status:** accepted
- **Decided by:** Claude (agent), on the parent session's task
- **Context:** A user reported that CC64 only sustained the Pianos. The engine routes CC64 correctly; a non-piano layer holds released keys only when its `pedals.sustped` flag is on. The Synth flag was off unless `--synth-sustain-pedal` was passed, although the hardware default is on (D97).
- **Decision:** `firmware_panel::live::live_options` sets `synth_sustain_pedal = true` for the windowed app only. Programs then apply their own Synth SUSTPED bit on load. The engine default, the offline render default and `render_hash` are unchanged. Organ stays off (hardware default 0); Shift + Layer A toggles it per layer.
- **Why:** The live app should play like the hardware where the default is verified (D97); the D22 gate protects offline reference renders, not interactive use.
- **Alternatives:** Flip the engine default (rejected: D22, changes renders); leave as is and document (rejected: the shipped app sustains nothing on Synth by default).
- **Impact:** `firmware_panel/live.rs` (tests), `main.rs`, `midi-and-control.md`, `crates/nord-plugin/src/aux_pedal_params.rs` (`ped_sustped_{5,6,7}` default on to match LLE/firmware), `crates/nord-plugin/src/lib.rs` (`new_plugin_engine` sets `synth_sustain_program = true` so loaded programs apply their own `synth_sustain` bits across load and host reset), `crates/nord-plugin/param-ids.snapshot`.
