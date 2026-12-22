### D150. SAMPLE audio comes out of the SY oracle through a decoded-PCM ring feed (`pcm`); the real packed stream still desyncs, pitch entry `e` stays modelled

- **Status:** proposed 2026-11-17
- **Decided by:** pending the user (task from the parent session; evidence [sample-stream-audio](../research/sample-stream-audio.md)). D150 chosen: D144 to D149 are on main or in open PRs (#500, #502, #504, #505, #503).
- **Context:** D143 showed 110 of 119 SAMPLE programs voice; nothing measured the audio. D112 left the real stream stalling after the first block.
- **Decision:** (1) Add `smp_stream` (resolve, extract packed stream and decoded PCM per program, modelled `e`), the `sharc-ref` `pcm` command (decoded PCM into the source ring ahead of the read position) and `tools/sample_stream_*.py`. (2) Report oracle audio for 10 programs: 5 valid (prepare in the k60 window) are non-silent, f0 within about 5 cents of native for 4, Finger Bass about +2290 c by its f0 pair (octave not in `e`), 20 to 23 dB under native. (3) Coverage of 119: prepare at k60 for 50, only at other keys 51, none 18.
- **Why:** The SY resampler, step word and ring read run as firmware; only the unpacker is bypassed, so level, spectrum and duration of the resampled voice can be compared to native.
- **Alternatives:** Wait for the unpacker desync fix (blocks all measurement); synthesise audio natively only (does not touch the oracle).
- **Impact:** New tools and tests, docs only otherwise. No default, golden or `render_hash` changes; `--sample-pitch fw` stays opt-in. Pitch agreement is by construction of the modelled `e`.
