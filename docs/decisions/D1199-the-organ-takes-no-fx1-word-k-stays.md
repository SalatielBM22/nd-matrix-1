### D1199. The organ takes no FX1 word; `K` stays next to the default piano

- **Status:** accepted
- **Decided by:** Claude, per D22, on the task of the organ half of OQ86; no default change.
- **Context:** D1183 read the verified organ chain against the firmware piano chain plus the FX1 SMP words (+9.10 dB, D475) within the video's range without `K`, but which FX1 bus the organ takes was not traced, and D475 had the SMP path past the DAC clip.
- **Decision:** the organ enters FX core 1 on the ungated strip word `+0x68` at unity, so `--organ-level chain` needs no FX1 term and `K` is not an FX1 gain. No default changes: `K = 2.8` stays `EMPIRICAL`. A change would move the organ and the piano together, with the owner's approval.
- **Why:** [organ-fx1-bus](../research/organ-fx1-bus.md). Seven organ programs and a word injection read unity. The SMP clip reading left out the hold gain and counted a muted voice. Without `K` the firmware pair puts the organ 0.1 to 6.7 dB under the hardware balance of three videos (mean error 3.2 dB against 4.1 for the defaults), but the LLE organ lane reads above native `chain`, and with it the first video has the organ 4.3 and 7.5 dB too loud.
- **Alternatives:** flip both sections to the firmware pair (rejected: under 1 dB better on the mean, a 7 to 11 dB loudness change for every program, no hardware recording); drop `K` alone (rejected: the organ then reads 6.4 to 13.7 dB under the default piano in those videos).
- **Impact:** no render changes. Notes that carried the SMP clip reading are corrected, `level_chain.rs` (tests only) pins the organ's unity gain, and `organ_piano_video_level.py` takes a `gain_db` per variant.
