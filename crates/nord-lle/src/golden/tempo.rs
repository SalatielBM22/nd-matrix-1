//! Opt-in program tempo for the golden path (`NS4_LLE_TEMPO_BPM=<bpm>`, default unset, OQ87).
//!
//! The replayed boot log was captured on a 120 BPM program. The ARM's only tempo write is
//! `DM(0xB016E)` of PNO core 1 (`docs/research/pump-clock-writer.md`), so one more message after
//! the boot stream gives the run the program's own Master Clock rate.

use nord_arm::machine::system::Message;

/// Environment variable read when the firmware world is opened.
pub const TEMPO_ENV: &str = "NS4_LLE_TEMPO_BPM";
/// PNO comm index of the ARM's message ports.
const PNO_COMM: u8 = 1;
/// VERIFIED: the tempo word of PNO core 1, store `0xC023D7B4` (`pump-clock-writer.md` s1).
const TEMPO_DM: u32 = 0xB_016E;
const STORE_PC: u32 = 0xC023_D7B4;

/// `None` when the variable is unset or empty; a tempo outside 30..=300 is an error.
pub fn parse(value: Option<&str>) -> Result<Option<f64>, String> {
    let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    match v.parse::<f64>() {
        Ok(bpm) if (30.0..=300.0).contains(&bpm) => Ok(Some(bpm)),
        _ => Err(format!("{TEMPO_ENV}: not a tempo in 30..=300: {v}")),
    }
}

/// The ARM message that sets the Master Clock rate to `bpm`.
pub fn message(bpm: f64) -> Message {
    Message {
        path: 2,
        comm: PNO_COMM,
        word1: 0x2800_0000 + 4 * TEMPO_DM,
        word2: nord_core::fx::pno_tempo_word(bpm),
        pc: STORE_PC,
        age: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_carries_the_captured_words() {
        for (bpm, word) in [(30.0, 0x0C_1468), (120.0, 0x30_51A1), (126.0, 0x32_BC1C)] {
            let m = message(bpm);
            assert_eq!((m.comm, m.word1, m.word2), (1, 0x282C_05B8, word));
        }
    }

    #[test]
    fn only_a_tempo_in_range_is_accepted() {
        assert_eq!(parse(None), Ok(None));
        assert_eq!(parse(Some(" ")), Ok(None));
        assert_eq!(parse(Some("95")), Ok(Some(95.0)));
        for bad in ["0", "29", "301", "NaN", "fast"] {
            assert!(parse(Some(bad)).is_err(), "{bad}");
        }
    }
}
