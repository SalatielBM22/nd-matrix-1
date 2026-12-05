# FX core 1 strip: which words change the host, and who writes them (round 46)

Checked: 2026-12-05.

Sources: `lle_golden --dir C:/tmp/lledir5` (B3 Old Forest) and `--dir C:/tmp/voxrun` (Vox), scenario `pno-key`, 3,500 ticks, with `NS4_LLE_CORE_ALIAS=pno1:pno2` and `NS4_LLE_STRIP_TX=pno2:c0000:fx1:2` ([lle-strip-tx](lle-strip-tx.md)); the `fx1` post lists of a 12,000-tick run (`--wav` writes `*_fx1_posts.txt`); [lle-fx-stage-install](lle-fx-stage-install.md) rounds 19 to 28. Scratch files stay local (D20, D128).

Question: which of the 260 strip words (`DM 0xC01BC..0xC02BF`) change the host output, and does the ARM write any of them?

## Method

261 runs per program (a baseline and one run per word): `NS4_LLE_DM_POKE=fx1:<0xC01BC + k>:3F800000:2000` (one write of 1.0 before tick 2000, after the FX core's own strip clear at boot; a poke at tick 800 changed nothing, because boot clears the strip), host hash and peak compared with the baseline. A word counts when the hash differs. Pokes hit the active half of the ping-pong pair (`0xC01BC` / `0xB003C`) only, so a word can only show up if that half is the read one at tick 2000 (the same words show up in four-word groups, which is the unroll of the reading code).

## Results

| Program | Words that change the host (strip offset) | Count |
|---|---|---|
| Vox (gates closed) | `+0x68..+0x6B`, `+0x8C..+0x93` | 12 |
| B3 Old Forest | `+0x08..+0x17`, `+0x28..+0x3F`, `+0x50..+0x6B`, `+0x78..+0x7B`, `+0x82..+0x85`, `+0x8C..+0x93` | 84 |

Poking `+0x68` to 1.0 raises the Vox peak from -39.3 to -16.3 dBFS, so the word is an input, not a parameter. The B3 words `+0x08..+0x17`, `+0x28..+0x3F`, `+0x50..+0x67` are the three gated bus chunks (round 32, 41); `+0x78..+0x7B` is the SMP port; `+0x82..+0x85` and `+0x8C..+0x93` have no known producer.

The ARM writes none of them: in the `fx1` post list of a 12,000-tick B3 run (every DSP message the ARM sent to FX core 1) no post address lies in `0xC01BC..0xC02BF` or `0xB003C..0xB0140`. The strip is the serial receive buffer of the three transmit blocks (round 26), filled by the tone chips, not a parameter block the ARM sends.

## Implications

- The stage weights `r10` / `r11` of round 23 are not ARM parameters in the strip. With Vox's gates closed only the two ungated inputs matter, and neither is a weight.
- The ARM's way to act on the stages is the post path to FX core 1 and core 2 (round 20: biquad sets, gain words), which the amp types change (round 22) without changing the host. So the host-side gap is not closed by feeding more strip words.
- Which chip produces `+0x82..+0x85` and `+0x8C..+0x93` is open: ORG core 1 (never keyed in these runs, round 27) is the first candidate.

## Follow-ups

- Find the producer of `+0x8C..+0x93` and `+0x82..+0x85` (ORG core 1 own or window blocks): key the ORG comm and repeat the scan.
- Scan with the other ping-pong half poked as well, and with value ramps instead of 1.0, to rule out a lucky buffer phase.
- Chase why the amp-type posts leave the host unchanged (round 22): which FX core 1 state they write and where the audio loop reads it.
