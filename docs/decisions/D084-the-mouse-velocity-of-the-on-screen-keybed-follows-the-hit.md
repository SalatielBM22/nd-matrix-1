### D84. The mouse velocity of the on-screen keybed follows the hit position along the key

- **Status:** proposed (pending the user's listening check). Supersedes D76.
- **Context:** D76 fixed the mouse velocity at 88. The 2026-11-15 listening test showed that key force changes the piano sound a lot, and the hardware Felt Upright demo is played at a median velocity of about 43, so a constant 88 is too hard and leaves no way to play soft.
- **Decision:** `keybed_velocity::velocity_at` maps the pointer position along the pressed key linearly to 20..127: top of the key (back) = 20, front tip = 127. A white key is `height` long, a black key `0.62 * height` (its own front tip is loud too). The computer keyboard (D80, default 88, C / V steps) and MIDI In are unchanged. No DSP default, golden or `render_hash` changes.
- **Why:** A real key is struck harder near its front tip; the mouse has no force, so the hit position is the only free axis. It gives the whole range, including the soft layers the hardware demo uses.
- **Alternatives:** Keep 88 (rejected: too hard); a velocity slider (rejected: slower to play, no per-note dynamics); a curve biased to soft values (rejected: no measured mouse-to-force law; the linear map is ASSUMED, a curve can follow the single-note hardware recordings); mouse speed (not available per click in egui).
- **Impact:** `crates/nord-gui/src/panel/keybed.rs`, new `keybed_velocity.rs` with tests; `docs/specs/visual-style-and-panel.md` keybed section; `computer_keys.rs` comment. Open: the 20 / 127 ends and the linearity are ASSUMED.
