# Nord Stage 4 User Manual v1.6X (Edition N) cross-check against `nord-core`

- **Checked:** 2026-12-21
- **Sources:** Nord Stage 4 User Manual, OS v1.6x, Edition N (part number 50522, 76 pages, PDF dated 2025-11-26), downloaded from the vendor site into the git-ignored `.reference/manual-v16x/` and read as text (`pdftotext -layout`). Page numbers below are the printed page numbers of that PDF. Vendor text is not quoted: only facts, ranges and names, in our words. Code and specs read: `crates/nord-core/src/{fx,organ,piano,synth,engine}`, `docs/specs/{effects-and-routing,piano-engine,synth-engine,organ-engine}.md`, `docs/OPEN-QUESTIONS.md`. The OS update page (v1.68) was not unpacked or run.
- **Question:** which documented behaviours, options, ranges or defaults of the manual are missing from or different in the native core, and could change the audio? Offline fidelity only.

## 1. Result in one paragraph

The core already implements almost everything the manual lists, and most items cite the manual page in code. The manual is thin on numbers (it gives almost no BPM, time, frequency or dB values for effects), so most "differences" are not contradictions but values the manual leaves open. Real gaps that can change audio: **Clav TIMBRE has no engine (7 pickup-EQ combinations)**, **Piano UNISON uses a fixed detune instead of neighbouring-key voices**, **Dyn Comp / String Res / Soft Release / Pedal Noise are not disabled for incompatible pianos**. One documentation error, corrected in this PR: [OQ65](../OPEN-QUESTIONS.md) used to say the manual gives 30..300 BPM, but v1.6X gives no Master Clock range at all.

## 2. Facts extracted from the manual (audio relevant)

| Area | Fact (manual page) |
|---|---|
| Organ models | B3, Vox, Farfisa, Pipe 1, Pipe 2 and a separate B3 Bass model; Layers A and B may use different models; both Layers share one effects chain (p.18-21) |
| B3 | 9 drawbars at 16, 5 1/3, 8, 4, 2 2/3, 2, 1 3/5, 1 1/3, 1 ft; vibrato V1-V3 and chorus C1-C3, per-Layer on/off, shared type; Percussion only on B3: on/off, Volume Soft/Normal, Decay Fast/Slow, Harmonic 2nd/3rd, single-trigger by default, polyphonic with Shift+Volume (p.19-20) |
| Vox | 7 drawbars; vibrato type and on/off shared by A and B; V3 is the modelled original (p.20) |
| Farfisa | drawbars act as register switches (pulled more than halfway = on); 9 voices (Bass 16, Strings 16, Flute 8, Oboe 8, Trumpet 8, Strings 8, Flute 4, Strings 4, 2 2/3); vibrato shared; V1, V2, C3 are the modelled originals (p.20-21) |
| Pipe 1 / 2 | 16 ft to 1 ft; Vibrato/Chorus switches to a looser-tuned model with chorus-like detune (p.21) |
| Swell | B3 and B3 Bass never reach silence; other models go to zero; one pedal can serve Morph and Swell (p.21, 60) |
| Organ velocity | organ always plays at nominal level, incoming MIDI velocity ignored (p.56) |
| Sound menu (organ) | Keyboard trigger High (default) / Low; B3 Tonewheel Mode Clean / Vintage 1 (default) / Vintage 2; B3 Click Normal (default) / High; Rotary bass/horn balance 70/30 .. 30/70 (50/50 default); rotor speed, rotor accel, horn speed, horn accel each Low / Normal (default) / High (p.58) |
| Piano types | Grand, Upright, Electric, Clav (Clavinet and Harpsichord), Digital, Misc (p.24) |
| Piano size | Sml: no pedal-down resonance samples; Med: middle range; Lrg: whole range; XL: fully mapped (p.24) |
| Piano options | KB Touch Heavy / Medium / Light; Dyn Comp 1-3 (3 = strongest, **v6 pianos only**); Soft Release (acoustic: longer release; EP: release damped; not for Clav/Harpsichord); String Res (pedal-down samples plus simulated sympathetic resonance; off for Sml and EP); Pedal Noise (needs Triple Pedal or SP-2); Unison 1-3 (transposed voices from neighbouring keys, stereo; 3 detunes most) (p.25-26) |
| Piano Timbre | acoustic: Soft, Mid, Bright; Electric: Soft, Mid, Bright, Dyno 1, Dyno 2; **Clav: 7 combinations** of Soft, Treble, Brilliant rockers (p.26) |
| Clav pickups | Model A neck, B bridge, C both in phase, D both out of phase (p.24) |
| Pedals | sustain with half pedaling (SP-2 / TP), sostenuto, soft (una corda); Pedal Noise level, String Res level each +/-6 dB (p.26, 58) |
| Pitch stick | Organ and Piano +/-2 semitones; Synth range selectable per Layer (p.18, 23, 28) |
| Synth modes | Samples, Analog (types Analog, FM-H, FM-I, Wave), Extern (p.28-30) |
| Synth pitch | -24..+24 semitones, fine +/-50 cents (p.28) |
| Osc Ctrl | Pure and Wave: no effect; Shape/Shape Sine: shape; Multi: detune; Sub: sub mix; Sync/Chop: sync; Super: detune and width in Unison; FM: modulation amount; Misc Bell: modulator pitch (p.29-30) |
| FM | 2, 3, 4 operators; Harmonic partial 0.5 .. 24; Inharmonic pitch -12 .. +48 semitones; algorithms A-E (p.30-31) |
| Filter | LP24, LP12, LP M (transistor ladder, 4 pole), LP+HP (12 dB LP and 12 dB HP in parallel, Res knob sets HP cutoff), HP (24 dB), BP (12 dB each side); KBD Track Off, 1/3, 2/3, 1; Drive Off, 1, 2, 3 (p.31-32) |
| Envelopes | Osc, Filter, Amp: Attack, Decay, Release; Decay at max = sustain; Velocity: Osc and Filter on/off, Amp 4 settings including off; Osc Env Amt bipolar; Env To Pitch (p.33) |
| LFO | Triangle, Sawtooth 1 (ramp down), Sawtooth 2 (ramp up), Square, S/H; destinations Osc Ctrl, Pitch, Filter; Master Clock sync (p.34) |
| Voice | Poly, Mono, Legato; note priority Lo / Hi (Mono and Legato only); Glide constant rate, Mono and Legato only, in Legato only on overlapping keys; Unison 1-3 without polyphony loss (p.34-35) |
| Vibrato | modes On, Dly, Wheel, A.T., Ped; Rate 2.0 .. 8.0 Hz; Amount 0 .. 10; Delay time 0.2, 0.7, 1.2, 2.0 s (p.37) |
| Arp / Gate | Arp, Poly, Gate; Direction Up, Down, Up/Down, Random; Zig Zag; Range 0 (played notes only) to 4 octaves in 1/3-octave steps; Gate: Range knob becomes envelope hardness; Pattern length 2..16, per-step gate, accent (needs velocity sensitivity), pan; Rate shown in quarter-note BPM, step = 1/8 note; Master Clock subdivisions 1/2 .. 1/32 with triplets; KB Sync; KB Hold with per-layer exclude (p.17, 35-37) |
| Master Clock | tap at least 4 times, tempo set with Program dial, **no range stated**; external MIDI clock overrides automatically; KBS Off / On / Soft (Soft: reset only after a pause longer than a quarter note); pedal tap; syncs Arp/Gate, Synth LFO, Delay, Mod 1 rate (p.39-40) |
| Split | up to 4 zones, 3 split points, 11 positions C2 to C7, xFade Off, +/-6, +/-12 semitones; Transpose +/-6 per program, Global Transpose +/-6, Fine Tune +/-50 cents (p.39-40, 57) |
| Morph | sources Wheel, A.T., Ctrl Ped; destinations: Layer Levels, Drawbars, Rotary speed, LFO Rate and Amount, Osc Ctrl, Filter Freq and Res, Arp/Gate Rate, Mod 1 Rate and Amount, Mod 2 Amount, Delay Tempo / Feedback / Dry-Wet, EQ Mid and Filter Freq, Drive, Reverb Dry-Wet; not applicable in Drawbar Live (p.38-39) |
| Mod 1 | A-Pan, Trem (full level at Amount 0), RM, A-Wah, Wah (LFO or Ped), Pump (LFO or Ped); each has a VARIATION; Master Clock sync for A-Pan, Trem, Wah, Pump (p.49) |
| Mod 2 | Phaser (Small Stone / Bi-Phase variation), Flanger (mono variation), Vibe (mono variation), Chorus (vintage variation; extra delay line above 50 % Amount), Ensemble (mono variation), Spin (speed ramps; variation shifts effect to lows) (p.50) |
| Delay | Tempo, Feedback, Dry/Wet, Ping Pong, Analog mode (pitch change on tempo change, slight distortion per tap), Tap Tempo, feedback Filter LP / HP / BP, feedback Effects ENS / VIBE / CHOR / FLAM (20 ms, variation 40 ms) / SPACE (50 % wet, variation 100 %), Global mode; Master Clock 1/2 .. 1/32, straight, swing, triplet, dotted (p.50-51) |
| Amp Sim / EQ | Twin, JC, Small, each with VARIATION; Drive; EQ Bass 100 Hz, Treble 4 kHz, sweepable Mid 200 Hz .. 8 kHz, +/-15 dB; To Rotary; LP24 and HP24 resonant filters with Bass, Treble, Drive available (p.51-52) |
| Compressor | Amount; Fast mode (quicker recovery); Global mode (p.52) |
| Reverb | six types: Spring, Booth, Room (VARIATION) and Stage, Hall, Cathedral (CHORALE); Bright / Dark for all; Dry/Wet fully wet at max; Global mode placed after Rotary and Layer fader (p.52-53) |
| Rotary | Slow/Fast, Stop mode with Free or fixed Angle, Close Mic, Drive (depends on source Level), Morphable speed, any Layer via To Rotary, Rotary last in the chain (p.52-53) |
| Output | Global or Per Program routing; single-output buses give a mono mix with mono-optimised piano and mono-adapted stereo effects (p.59) |
| MIDI velocity curves | Aux KB curve Soft / Medium / Hard; Extern keyboard velocity Soft / Mid / Hard (p.58, 63) |

## 3. Differences that can change audio

Likelihood: how probable the difference changes the sound of a typical affected program (H high, M medium, L low).

| # | Manual (page) | Core (file) | Difference | Likelihood | Action |
|---|---|---|---|---|---|
| D1 | Clav TIMBRE is 7 pickup-EQ combinations, separate from the piano set (p.26) | `piano.rs` `PianoTimbre` has Off, Soft, Mid, Bright, Dyno1, Dyno2; `piano/timbre_gain.rs` `raw_of` collapses the Clav masks 6 and 7 to Bright; `docs/specs/piano-engine.md` s4 says "no Clav timbre yet"; the GUI keeps `clav_timbre` bits as UI only (`nord-gui/.../ui_state/piano.rs`) | Every Clav program with a non-zero Timbre plays with an acoustic-piano contour or none | H for Clav/Harpsichord programs with Timbre set | Bean `ns4-cl4v` |
| D2 | Amp VARIATION changes Twin, JC and Small (p.51) | `fx/amp_eq.rs` selects distinct firmware types (`fw_amp_types::type_for`) or native cabinet coefficients by `amp_variation`; test `test_cabinet_variation_switch_redesigns_filters` (`fx/tests_chain.rs`) | none: implemented (the stale doc comment at `fx/mod.rs:332` still says "not modelled"; the code is the source of truth) | n/a | withdrawn after review |
| D3 | Piano UNISON adds transposed voices from neighbouring keys, a stereo effect; level 3 detunes most (p.26) | `piano.rs` unison: fixed symmetric detune 3.5 / 7.0 / 11.5 cents on the same key | Mechanism differs; stereo width and beating are not the same | M on EP and acoustic programs with Unison on | Bean `ns4-pn7u`, OQ73 |
| D4 | Dyn Comp works with v6 pianos only; String Res is off for Sml and EP; Pedal Noise and Soft Release have per-type limits (p.25-26) | `piano.rs`: `dyn_comp`, `string_resonance_enabled`, `soft_release` apply to every piano; no version or size check | A stored Dyn Comp on an older or incompatible piano is audible in the core but silent on the instrument | M (depends on the library mix) | Bean `ns4-pn7u` |
| D5 | Soft Release on an EP strongly damps the release; on acoustics lengthens it (p.25) | `piano.rs:1137` one scale (0.45 vs 0.30) for all types | EP release not damped | L-M | Bean `ns4-pn7u` |
| D6 | Delay Master Clock has swing (S) steps (p.51) | `fx/tables.rs` uses x8/7 as a placeholder (ASSUMED); `fx/fw_delay_sync.rs` carries the firmware lengths for S entries | Swing taps land at a different time in the native table | L (swing is rare) | OQ72 |
| D7 | Arp RANGE: "up to 4 octaves in 1/3-octave steps" (p.17) and "2 octaves and a fifth" example, 0 = played notes (p.35) | `synth/arp_order.rs`: 4 semitones per third (ASSUMED), 10 detents, the manual's own example does not fit | Top note of fractional ranges may be off by a few semitones | L-M on fractional ranges | OQ71 answered by [arp-range-law](arp-range-law.md) |
| D8 | Master Clock: no tempo range given (p.39-40) | Master Clock clamps: `fx/types.rs` 30..300, firmware-synced delay `fx/fw_delay_sync.rs` 30..240 (the Synth's own RATE dial, `synth/arp_rate.rs` 16..1200, is a separate control) | OQ65 attributes 30..300 to the manual: not in v1.6X. Only matters above 240 BPM or below 30 | L | Fix OQ65 wording, no code change |
| D9 | Sample Vibrato Rate and Amount range come from the sample (p.37) | `synth/sample_preset.rs`: one stand-in 5.5 Hz and one amount law | Already tracked in `synth-engine.md` (ASSUMED); PR 977 reworks the preset | M for sample programs | none here |

## 4. Checked and consistent (no action)

Effect type lists and counts (Mod 1 six, Mod 2 six, Delay filters and feedback effects, Amp three plus To Rotary, LP24, HP24, Reverb six types with Bright/Dark/Chorale, Compressor Fast, Global Delay/Compressor/Reverb sharing), EQ band centres (`fx/tables.rs` `EQ_BASS_HZ` 100, `EQ_TREBLE_HZ` 4000) and Mid sweep 200..8000 Hz and +/-15 dB (`fx/amp_eq.rs`), Rotary bass/horn steps (`organ/types.rs` `ROTARY_BASS_HORN_BALANCES`), Rotary stop angle and close-mic (`organ/rotary.rs`, `organ/rotor_stop.rs`), B3 swell floor (`engine/pedals.rs` `B3_SWELL_FLOOR`), organ ignores velocity (`engine/midi_dispatch.rs`), PSTICK lists (`engine/pstick.rs`), Global Transpose +/-6 and Fine Tune +/-50 (`engine/settings.rs`), split xFade 6 / 12 (`morph.rs` `CrossfadeWidth`), KBD Track four steps (`synth_params.rs`), Vibrato rate 2..8 Hz and Amount 0..10 (`cbin/synth_preset.rs`, `synth_params.rs`), LFO shapes (`synth_types.rs`), Arp modes Up/Down/Up-Down/Random/Poly/Gate, Reverb Spring/Booth/Room VARIATION and Stage/Hall/Cathedral Chorale (`fx/reverb.rs`, `fx/reverb_variation.rs`), Percussion options and POLY mode (`organ/percussion_poly.rs`, `organ/mod.rs`). Not re-audited here: FM partial and pitch ranges, filter Drive step values, Tonewheel Mode and Click multipliers (code carries the manual labels; values are tagged in their files).

## 5. Implications

- D1, D3 and D4 are real audio gaps and are filed as beans; none is a trivial constant, so no code was changed.
- The manual cannot settle numeric laws (EQ curves of the Clav rockers, amp variations, unison detune). The LLE or the firmware must: the firmware values of `kEq` for Clav and `kAmpTypeNew` 1..6 are the candidates ([fx-type-map](fx-type-map.md) s8, [piano-timbre-gain](piano-timbre-gain.md)).
- OQ65 no longer cites the manual for a BPM range (reworded in this PR); the range still needs the firmware or hardware.

## 6. Follow-ups

- Beans: `ns4-cl4v` (Clav TIMBRE), `ns4-pn7u` (Piano feature gating and Unison).
- Open questions OQ71 to OQ74 in `docs/OPEN-QUESTIONS.md` (renumber on merge).
- Re-run this cross-check when a manual newer than Edition N appears.
