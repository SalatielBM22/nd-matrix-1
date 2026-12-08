# Chain tap census: follow-up briefs

Briefs for the beans of [chain-tap-census](chain-tap-census.md). Evidence: that note and `data/chain-tap-census.csv`. Rules: `AGENTS.md`, new behaviour opt-in, no firmware bytes (D20, D128).

## Host-scale taps per engine
Causes 1, 3, 6, 7, 10. Only the PNO core 1 lane is a host word. Add a tap per engine on the same scale (post layer gain, before FX): SY ring unsaturated (64 of 83 SAMPLE programs read exactly -19.3 dBFS), PNO core 2 after the layer gain (today the voice record: corr 0.08 with native on 119 synth programs), SMP with program level, layer B (33 programs). Done = per tap kind a held-window RMS in DAC terms and a median gap under 6 dB spread, census rerun. First result: [host-scale-taps](host-scale-taps.md) (the layer level alone does not make any tap host scale; next steps there).

## SAMPLE voice starts, SY ring silent (7 programs)
Oo Pad Whl, Hangar Choir, Pillow Fight, Helium Whl, Bell Strings, Glass Pad, Unclocked Pad: go 1 to 2, voice0 playing at tick ~903, audio_ticks 0, SY peak 0, while native sounds (-12.9 to -43 dBFS). Find why the ring stays 0 (key range, bound sample, voice gate D143) and whether the firmware sounds them. Done = cause per program, fix opt-in if wiring.

**Answered (bean `ns4-ciwx`, D301, [sample-sy-slots](sample-sy-slots.md)):** six programs write SY frame word 2 or 4 (sample on layer B or C) and the tap reads layer A only; the opt-in `slots` tap (`sharc-live --sy-slots 3`) hears all six. Unclocked Pad starts no voice in the census hold (layer B arpeggiator at 16 bpm). Open: the downstream consumer of frame words 2 to 5 (bean `ns4-n14d`), Unclocked Pad with a long hold (`ns4-9qat`).

## Wavetable / SUPER words at +14 dBFS
Dance Lead, Gravity Whl, Super Org Punch, Scream Lead AT, Shiny Synth Keys: PNO core 2 window peaks +14.2..+14.9 dBFS (others stay under +4). Check whether the L2 wavetable forward (D170) skips a scale or whether the window sees pre-gain words; compare with a SUPER program that reads normally. Done = rule that explains the 5, test or research note.

## Arp hold in native renders and quiet native programs
5th Poly Arp renders silent for 0.25 s (chain holds 15,000 ticks); ZigZag Arp J3, ScissorSplit Whl, Dramatic Opening are far because the held window misses steps. Also 19 programs (18 without the silent 5th Poly Arp) peak below -35 dBFS native (Glow Chords Whl -56.4, J3 80 Underscore -48.6, Heart Strings II -42.0): check gain staging and filter state. Done = render with arp-aware hold length, list of truly quiet programs with cause.
