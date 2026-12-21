# FX enable gating: what turns a unit on and off, and the type ids swept with effects enabled

- **Checked:** 2026-12-21
- **Sources (local, never committed):** `target/fw_unpacked/bank0_CODE.bin` and `bank0_SRAM.bin` (OS v1.66, container fnv1a64 `5fd75f195e3671be`), ARM harness `tools/arm_steady.py` / `tools/fx_clients.py`, `capstone` listings. Committed derived data (addresses and words): [data/fx-enable-gate.csv](data/fx-enable-gate.csv), [data/fx-enable-sweep.csv](data/fx-enable-sweep.csv). Builds on [fx-contexts](fx-contexts.md) s7, [lle-fx-stage-install](lle-fx-stage-install.md) rounds 11 to 14 and [fx-chain-install](fx-chain-install.md).
- **Question:** what turns each effect unit on and off, which code consumes the command, and what do the type ids install with the effects enabled?

## 1. Answer

| Step | What happens | Where | Tag |
|---|---|---|---|
| 1. Edit | `Edt_Effects_k*Enable` handler reads its id and the master `Edt_Com_kFxEnable` (`0xd1`, default 1); the effective value is `Enable == 1 AND kFxEnable == 1`; it compares with the unit's current byte and calls the pump's vtable slot `+0x24` | handler `0xC010E774` (Fx1; the master is read at `0xC010EFA4`), unit `+0xE8` is the pump, `+0xFC` the current Fx1 byte | VERIFIED (listing; the AND for every enable id by run) |
| 2. Command | `0xC021EB80 (pump, task, on)` sets the task flag bit 0 (on) or bit 1 (off) and arms a timer; turning a live (state 4) task off adds `0x120` timer ticks of fade | pump vtable `0xC0443C84` slot `+0x24` | VERIFIED (listing, run) |
| 3. Consumer | **The ARM's own stage pump**: timer callback `0xC022D96C` calls `0xC021EEA0 (pump, 0)` (disable and cleanup phase) and, when nothing is busy, `(pump, 1)` (install) | `0xC022D96C`, `0xC021EEA0` | VERIFIED (hit counts after one enable edit) |
| 4. Install | The pump takes a free write slot and posts the stage record: routine pointer, state pointer, link and gain `+0.005` (`0x3BA3D70A`); task state 4 | writers `0xC021D928 / DA80 / DC14`, records `DM 0xB63EE + 8 k` (FX cores), `0xC2F4A ..` (PNO) | VERIFIED (run) |
| 5. Off | Gain `-0.005` (`0xBBA3D70A`, fade out), after the delay the routine pointer is cleared; amp, delay and reverb first run a clear routine (`0x123203`, `0x120D15` / `0x1238C9`, `0x120F7E`) | same | VERIFIED (run) |
| 6. DSP side | The DSP does not receive an enable command. The chain dispatcher calls whatever routine pointer is in the record; a removed stage is a zero pointer or a null link | [fx-oracle-live](fx-oracle-live.md) | EMPIRICAL (reading of the writes) |

So "the command" queued at [fx-contexts](fx-contexts.md) s7 is a task flag plus a timer, not a DSP message, and the consumer is ARM code. The earlier "no DSP message in 2 M instructions" is the empty slot pool: without a free slot the pump skips the task (`0xC021F408`), so the flag stays set and nothing is posted.

**The one condition not found:** what creates the free write slots on hardware ([lle-fx-stage-install](lle-fx-stage-install.md) s2 round 11). This note fabricates them, as `nord_lle::fx_install_at` does (ASSUMED: slot layout and which stage row a slot names).

**The `core:` prefix in the two CSVs is not evidence.** The fabricated slot kind picks the destination core: container 0 gets kind `0x23 ..` and container 1 kind `0x00 ..`, as in `fx_install_at`, and in these captures `0x23` reached the address window of FX core 2 (`>= 0x28800000`) and `0x00` that of core 1. The routine pointers did not change between this layout and `0x23 ..` in both containers: only Amp type 7, which uses container 1, changed its prefix (2 sweep rows). The pointers posted are core 1 entries also when the record goes to the core 2 window, so the fabricated row does not match the task. This agrees with round 18 of [lle-fx-stage-install](lle-fx-stage-install.md) and not with the name `KIND_CORE1` (round 14); not resolved here.

## 2. Enable id to stage task (VERIFIED, `data/fx-enable-gate.csv`)

Every unit kind (synth L0, organ L3, piano L4, organ L9) flags the same task index. The task's module vtable identifies it.

| Enable id | Task | Module vtable |
|---|---|---|
| `kFx1Enable` | 0 (the type then selects the task, section 3) | `0xC02BAF7C` |
| `kFx2Enable` | 5 (same) | `0xC02BB210` |
| `kAmpEnable` | 12 | `0xC04437D8` |
| `kCmpEnable` | 13 | `0xC04414EC` |
| `kDlyEnable` | 14 (delay) and 15 (feedback effect) | `0xC04419AC`, `0xC04436CC` |
| `kRvbEnable` | 23 | `0xC02BB474` |
| `Edt_OrgCom_kEffectsLeslieEnable` | none on the unit's pump | open |

- With `kFxEnable = 0` no enable id flags a task or writes anything (26 of 26 cases).
- The pump balances DSP load across lanes (`0xC021E6EC`): enabling delay on top of Fx1, Fx2, compressor and reverb set the reverb's off flag in one run with 5 slots (observed once; the capacity table is not decoded).

## 3. Type ids swept with the effect enabled (`data/fx-enable-sweep.csv`)

177 rows: synth L0, organ L3 and piano L4 times every value of `kFx1Type`, `kFx2Type`, `kDlyFbFxType`, `kRvbType`, `kAmpTypeNew`, plus the compressor. Every row posts a routine pointer.

| Finding | Tag |
|---|---|
| Synth and piano pointers are all FX core 1 entries of the static descriptor table ([data/fx-chain-install.csv](data/fx-chain-install.csv)). All but `0x120630`, `0x1206B0`, `0x1208AF`, `0x120FDB` and `0x1211C1` (compressor, delay, multi-tap reverb) have the core 2 twin of the same run at pc - `0x974`, which confirms the type to module table of [fx-contexts](fx-contexts.md) s4 for them | VERIFIED (`tools/tests/test_fx_enable.py`) |
| The organ unit installs PNO-image copies: Fx1, Fx2 and Amp at the synth pointer `+ 0x367` for every type; delay, compressor and multi-tap reverb are at other offsets | VERIFIED (same test for Fx1, Fx2, Amp) |
| `kAmpTypeNew` never changes the routine (`0x1231CF` synth and piano, `0x123536` organ): amp type is data | VERIFIED |
| Delay routine differs by unit kind: synth `0x1208AF`, piano `0x1206B0`, organ `0x1208D9`. The native `FwDelay` models `0x1206B0` | VERIFIED |
| The delay always installs a second stage for the feedback effect; types 0, 1, 6 use `0x123798` (CHOR 4), 2, 3 ENS, 7 CHOR 5 | VERIFIED |
| Multi-tap reverb types 2 to 11 use wrapper `0x120FDB` on the synth unit and **`0x1211C1` on the piano unit** (the "second module routine" of ROADMAP 7b.4) | VERIFIED (pointer); why is ASSUMED (unit kind) |
| Spring (types 0, 1): `0x124AF2` synth, `0x124CD0` piano, `0x125037` organ | VERIFIED |
| No DM word outside the stage records is written only with the effect on, except 64 words at `0x94384 ..` / `0x94405 ..` for reverb types 0, 1, 6 on the synth and piano units (words written only with it off, and values, were not compared) | VERIFIED (on-only sets) |
| `kRvbType` 6 with the reverb on: the ARM's words equal the derived table [data/fx-reverb-type6-words-derived.csv](data/fx-reverb-type6-words-derived.csv) **64 of 64** on synth L0 (they had no ARM capture, [reverb-leftovers](reverb-leftovers.md)) | VERIFIED (`--type6`) |

## Reproduce

Needs the OS v1.66 image ([AGENTS.md](../../AGENTS.md) "Local reference data"). The sweep takes about 14 min on 4 cores.

```bash
uv run --with unicorn python -I tools/fx_enable.py target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --cache target/settled.snap --sweep docs/research/data/fx-enable-sweep.csv
```

```bash
uv run --with unicorn python -I tools/fx_enable.py target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --cache target/settled.snap --units 0,3,4,9 --gate docs/research/data/fx-enable-gate.csv
```

```bash
uv run --with unicorn python -I tools/fx_enable.py target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --cache target/settled.snap --type6
```

```bash
uv run pytest tools/tests/test_fx_enable.py
```

## Implications

- The native engine needs no new gate: per-layer enables already exist, and the firmware adds only a global AND, a fade of about 12 ms on removal (288 ticks at 24 kHz, D130) and a load balancer. None is changed here.
- LLE runs that want effects must fill the slot pools and set both enables.

## Follow-ups

- The producer of the free write slots on hardware.
- Which core slot kinds `0x00` and `0x23` reach (round 14 against round 18 of [lle-fx-stage-install](lle-fx-stage-install.md)).
- The Leslie enable path (no unit pump task).
- Live oracle comparisons for the organ (PNO image) copies and the piano reverb wrapper `0x1211C1` ([fx-lle-coverage](fx-lle-coverage.md)).
