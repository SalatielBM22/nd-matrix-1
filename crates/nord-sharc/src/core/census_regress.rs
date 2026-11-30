//! Regression fixture of the firmware-instruction census diff.
//!
//! VERIFIED: `census_measured.txt` holds the CCES 2.12.1 ADSP-21489 simulator's output for every case
//! of `census_cases.txt` (`docs/research/sharc-seq/census_regress.py` picks them from a full
//! `census_diff.py` run): one instruction per firmware shape that ever showed a model-versus-simulator
//! difference (long-word moves, SIMD register and memory moves, per-element conditions, shifter flags,
//! sticky and ASTAT writes, multifunction flags ...) with six random core states each, plus a sweep of
//! every condition code over all combinations of AZ AV AN AC and AF. Every line is the dumped state
//! (107 words) and the scratch words the instruction changed.
use super::census::{compact, run_cases, scratch_of};

const FIXTURE: &str = include_str!("../../../../docs/research/sharc-seq/census_fixture.txt");
const CASES: &str = include_str!("../../../../docs/research/sharc-seq/census_cases.txt");
const MEASURED: &str = include_str!("../../../../docs/research/sharc-seq/census_measured.txt");
const N_STATE: usize = 107;

/// Replays `cases` on the model and compares with the simulator output `measured`.
fn check(cases: &str, measured: &str) {
    check_with(FIXTURE, cases, measured);
}

/// [`check`] with the probe fixture of the target (`census21_fixture.txt` for the ADSP-21571).
fn check_with(fixture: &str, cases: &str, measured: &str) {
    let scr = scratch_of(cases);
    let got = run_cases(fixture, cases).unwrap();
    let want: Vec<&str> = measured.lines().collect();
    let got: Vec<String> = got.lines().map(|l| compact(l, &scr, N_STATE)).collect();
    assert_eq!(got.len(), want.len(), "one output line per case");
    let cases: Vec<&str> = cases.lines().skip(1).collect();
    let bad: Vec<String> = (0..got.len())
        .filter(|&i| got[i] != want[i])
        .map(|i| {
            format!(
                "case {i} ({}): got {} want {}",
                &cases[i][..12],
                &got[i][..40],
                &want[i][..40]
            )
        })
        .collect();
    let shown = bad[..bad.len().min(20)].join(
        "
",
    );
    assert!(
        bad.is_empty(),
        "{} cases differ (first shown):
{shown}",
        bad.len()
    );
}

#[test]
fn model_matches_the_simulator_on_every_census_regression_case() {
    check(CASES, MEASURED);
}

const EXTRA_CASES: &str =
    include_str!("../../../../docs/research/sharc-seq/census_extra_cases.txt");
const EXTRA_MEASURED: &str =
    include_str!("../../../../docs/research/sharc-seq/census_extra_measured.txt");

/// VERIFIED on the ADSP-21489 simulator (`census_probe.py`, 461 cases): the former census-diff
/// gaps. Shift-immediate counts (8-bit signed: `BY 256` shifts by 0, 225 cases), the conditions
/// MV and MS and the per-element swap `IF cc R14 <-> S3` (all 32 condition codes x 6 states,
/// 180 cases), `STKYx/STKYy/ASTATx/ASTATy = DM(a) (LW)` (16 cases) and `IF cc M12 = DM(I0, M0)`
/// in SIMD mode (40 cases). Each of these failed on the model before the fix.
#[test]
fn model_matches_the_simulator_on_the_closed_census_diffs() {
    check(EXTRA_CASES, EXTRA_MEASURED);
}

const PLUS_FIXTURE: &str = include_str!("../../../../docs/research/sharc-seq/census21_fixture.txt");
const PLUS_CASES: &str = include_str!("../../../../docs/research/sharc-seq/plus_cases.txt");
const PLUS_MEASURED: &str = include_str!("../../../../docs/research/sharc-seq/plus_measured.txt");

/// VERIFIED on the ADSP-21571 cycle-accurate simulator: 120 random full core states written by the
/// loader and read back after a no-op (ASTATx/y, STKYx/y write masks of SHARC+).
#[test]
fn sharc_plus_system_register_masks_match_the_21571_simulator() {
    let scr = scratch_of(PLUS_CASES);
    let got = run_cases(PLUS_FIXTURE, PLUS_CASES).unwrap();
    let want: Vec<&str> = PLUS_MEASURED.lines().collect();
    let got: Vec<String> = got.lines().map(|l| compact(l, &scr, N_STATE)).collect();
    assert_eq!(got.len(), want.len());
    let bad = (0..got.len()).filter(|&i| got[i] != want[i]).count();
    assert_eq!(bad, 0, "{bad} of {} cases differ", got.len());
}

const PLUS_CENSUS_CASES: &str =
    include_str!("../../../../docs/research/sharc-seq/plus_census_cases.txt");
const PLUS_CENSUS_MEASURED: &str =
    include_str!("../../../../docs/research/sharc-seq/plus_census_measured.txt");

/// VERIFIED on the ADSP-21571 cycle-accurate simulator: the 295 cases of the full census
/// (49,722 cases, `docs/research/sharc-plus-census.md`) on which the model with the SHARC+ masks
/// differed and that are not probe artefacts: the dual-memory multiplier+ALU flags (about 218 cases),
/// NaN products, `MODIFY` of I7, `STKYx = DM(a) (LW)`, the conditional `FEXT`/`LSHIFT` words.
/// (The 25 left out are the two harness artefacts, see `census_diff.out_of_table`.)
#[test]
fn the_sharc_plus_census_differences_are_closed() {
    check_with(PLUS_FIXTURE, PLUS_CENSUS_CASES, PLUS_CENSUS_MEASURED);
}

const PLUS_PROBE_CASES: &str =
    include_str!("../../../../docs/research/sharc-seq/plus_probe_cases.txt");
const PLUS_PROBE_MEASURED: &str =
    include_str!("../../../../docs/research/sharc-seq/plus_probe_measured.txt");

/// VERIFIED on the ADSP-21571 simulator (719 probe cases, 2,000-case probe runs of 2026-11-29):
/// NaN products of 13 x 13 special values, `MODIFY` and `DM(Ii, M1)` with CBUFEN over I3, I6, I7,
/// I11, I15 with L = 0 and 16, ASTAT/STKY long-word and plain loads in scalar and SIMD mode,
/// 12-bit shift counts, word bit 22 of the shift immediate, FEXT/FDEP length and position sweeps,
/// the SIMD MR twin after `MRF = 0`, `DM(imm, I7)` inside the table.
#[test]
fn the_sharc_plus_probe_cases_match_the_simulator() {
    check_with(PLUS_FIXTURE, PLUS_PROBE_CASES, PLUS_PROBE_MEASURED);
}

const MR2_CASES: &str = include_str!("../../../../docs/research/sharc-seq/census_mr2_cases.txt");
const MR2_MEASURED: &str =
    include_str!("../../../../docs/research/sharc-seq/census_mr2_measured.txt");
const MR2SEQ_CASES: &str =
    include_str!("../../../../docs/research/sharc-seq/census_mr2seq_cases.txt");
const MR2SEQ_MEASURED: &str =
    include_str!("../../../../docs/research/sharc-seq/census_mr2seq_measured.txt");

/// VERIFIED on the ADSP-21489 simulator (`census_probe.py`, 120 random states): after the
/// firmware sequence `MR1F = R3, R1 = DM(-30, I0)`, `MR0F = R4, R2 = DM(-28, I0)`,
/// `MRF = MRF + R1 * R2 (SSF)` (PNO core 1, `0x1211C4`, run every pass) the whole dumped state,
/// MR2F included, equals the model: the MR2F read-back artefact below is not visible there.
#[test]
fn the_firmware_mr1f_sequence_matches_the_simulator() {
    check(MR2SEQ_CASES, MR2SEQ_MEASURED);
}

/// VERIFIED (same probe, `MR1F = R3, R1 = DM(-30, I0)` alone, 120 states, 28 differ): a register
/// read of MR2F right after a negative `MR1F = Rn` gives `0000FFFF` in the simulator when bit 15
/// of the previous MR2 was clear, `FFFFFFFF` when it was set (positive R3: 0 in both). The model
/// always sign-extends the 16-bit MR2 on read (`multiplier.rs`, VERIFIED on multiplier results
/// by `fixed_measured.rs`), so these 28 cases differ in exactly the MR2F word, simulator
/// `0000FFFF`, model `FFFFFFFF`. The artefact is pinned here; it does not reach any firmware
/// read (the accumulate that follows takes MR2 as a 16-bit value, test above).
#[test]
fn the_single_mr1f_mr2f_readback_artefact_is_exactly_the_documented_one() {
    let scr = scratch_of(MR2_CASES);
    let got = run_cases(FIXTURE, MR2_CASES).unwrap();
    let want: Vec<&str> = MR2_MEASURED.lines().collect();
    let mut differing = 0;
    for (g, w) in got.lines().map(|l| compact(l, &scr, N_STATE)).zip(want) {
        if g == w {
            continue;
        }
        differing += 1;
        let (gt, wt): (Vec<&str>, Vec<&str>) = (g.split(' ').collect(), w.split(' ').collect());
        let diff: Vec<(&str, &str)> = gt
            .iter()
            .zip(&wt)
            .filter(|(a, b)| a != b)
            .map(|(a, b)| (*a, *b))
            .collect();
        assert_eq!(diff, vec![("FFFFFFFF", "0000FFFF")], "{g} vs {w}");
    }
    assert_eq!(differing, 28);
}
