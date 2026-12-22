### D470. FX enable gating is recorded from the ARM stage pump, and the native gate stays as it is

- **Status:** accepted (renumber on merge; D470 to D474 reserved for this task). No native or default change.
- **Decided by:** research task (ROADMAP 7b.4 enable gating, FX comparison inventory).
- **Context:** Enable edits sent no DSP message and the consumer of the queued command was unknown ([fx-contexts](../research/fx-contexts.md) s7). Some effects and types had no oracle comparison.
- **Decision:** Record the mechanism ([fx-enable-gating](../research/fx-enable-gating.md)): `Enable AND kFxEnable` flags a task on the unit's pump; the ARM pump `0xC021EEA0` installs and removes the stage. The sweep fabricates the free write slots the pump needs, as `fx_install_at` does (ASSUMED layout). `fx_vs_oracle.py` gains `RVBM-6`, `REVERB1` and `COMPROW`; `fx_live_native reverb0` takes `--ty 1`. The native engine keeps its per-layer enables.
- **Why:** The firmware adds only a global AND, a removal fade and a load balancer; none is needed for offline fidelity of one layer, and a default change needs the owner (D22).
- **Alternatives:** Add a native global FX switch and removal fade now (deferred, no oracle comparison would cover it); find the slot producer first (not needed for the sweep).
- **Impact:** `tools/fx_enable.py`, `tools/fx_vs_oracle.py`, `tools/fx_oracle_live.py`, `fx_live_native`, two research notes, two derived CSVs.
