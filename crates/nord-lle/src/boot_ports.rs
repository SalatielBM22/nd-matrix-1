//! Opt-in capture of the ARM's real EMIFA DSP port writes during `Arm0` boot
//! (`lle_engine_run --keep-boot-ports` or `NS4_LLE_BOOT_PORTS=1`).
//!
//! During `Machine::boot_system` the firmware recalls the stored program from EEPROM and sends
//! synth cutoff and envelope words (`0xC011BA3C -> 0xC011BD60..84 -> 0xC0017088`) to the real
//! EMIFA ports (`REAL_PORTS` in `nord_arm::machine::sysbus`). `Arm0::from_booted` installs the
//! harness fake ports after boot, and without `SysBus::capture_real_ports()` enabled before
//! `boot_system()` those boot-recall words never enter `SysBus::messages`.
//!
//! `Arm0::boot` and `Arm0::boot_with` do **not** read [`BOOT_PORTS_ENV`]; only callers that opt
//! in explicitly (such as `lle_engine_run`) pass `keep_boot_ports = true` to
//! [`crate::arm::Arm0::boot_with_options`], so golden worlds, tests, and default digests remain
//! independent of the process environment.

/// Environment variable read by `lle_engine_run` to opt into boot-recall real-port capture.
pub const BOOT_PORTS_ENV: &str = "NS4_LLE_BOOT_PORTS";

/// Strict parser for [`BOOT_PORTS_ENV`]: accepts only `"1"`, `"true"`, or `"yes"`
/// (ASCII case-insensitive, trimmed).
pub fn parse_env(value: Option<&str>) -> bool {
    matches!(
        value.map(str::trim),
        Some(v)
            if v == "1"
                || v.eq_ignore_ascii_case("true")
                || v.eq_ignore_ascii_case("yes")
    )
}

/// True when [`BOOT_PORTS_ENV`] is set to `"1"`, `"true"`, or `"yes"`.
pub fn enabled() -> bool {
    parse_env(std::env::var(BOOT_PORTS_ENV).ok().as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arm::{Arm0, ArmHost};
    use nord_arm::machine::boot::LOAD_BASE;
    use nord_arm::machine::Machine;

    /// Build a minimal ARM machine whose `boot_system` writes one path-2 comm-1 message
    /// (the Boxxx layer A cutoff address `0x28B8_0BA4`, pad `0`, value `0xDC00_0000`) to the real
    /// PNO EMIFA port `0x6200_4014`, then stops at `main_loop`.
    ///
    /// Deliberately does **not** call `capture_real_ports()` so tests must go through
    /// [`Arm0::boot_machine_with_options`].
    fn synthetic_boot_writer() -> Machine {
        let mut m = Machine::new();
        m.bus.mem.map(LOAD_BASE, 0x10_0000);
        m.bus.mem.map(0xBFFE_0000, 0x0020_0000); // stack
        let start = LOAD_BASE + 0x1000;
        let stop = LOAD_BASE + 0x1040;
        m.layout.app_thunk = start;
        m.layout.main_loop = stop;
        let lit_port = LOAD_BASE + 0x1080;
        let lit_w1 = LOAD_BASE + 0x1084;
        let lit_w2 = LOAD_BASE + 0x1088;
        m.bus.mem.write32(lit_port, 0x6200_4014);
        m.bus.mem.write32(lit_w1, 0x28B8_0BA4);
        m.bus.mem.write32(lit_w2, 0xDC00_0000);
        let code: [u32; 8] = [
            0xE59F_0078, // ldr r0, [pc, #0x78] -> 0x1080
            0xE59F_1078, // ldr r1, [pc, #0x78] -> 0x1084
            0xE580_1000, // str r1, [r0]
            0xE3A0_1000, // mov r1, #0
            0xE580_1000, // str r1, [r0]
            0xE59F_106C, // ldr r1, [pc, #0x6C] -> 0x1088
            0xE580_1000, // str r1, [r0]
            0xEA00_0007, // b stop (0x1040)
        ];
        for (i, insn) in code.iter().enumerate() {
            m.bus.mem.write32(start + 4 * i as u32, *insn);
        }
        m.bus.mem.write32(stop, 0xEAFF_FFFE); // b .
        m
    }

    #[test]
    fn env_flag_is_strict_and_defaults_off() {
        assert!(!parse_env(None));
        assert!(!parse_env(Some("")));
        assert!(!parse_env(Some("0")));
        assert!(!parse_env(Some("false")));
        assert!(!parse_env(Some("no")));
        assert!(!parse_env(Some("2")));
        assert!(!parse_env(Some("maybe")));
        assert!(parse_env(Some("1")));
        assert!(parse_env(Some(" 1 ")));
        assert!(parse_env(Some("true")));
        assert!(parse_env(Some("TRUE")));
        assert!(parse_env(Some("yes")));
        assert!(parse_env(Some("Yes")));
    }

    #[test]
    fn boot_machine_with_options_drops_by_default_and_keeps_when_enabled() {
        let mut arm_off = Arm0::boot_machine_with_options(synthetic_boot_writer(), false)
            .expect("synthetic boot with capture off");
        let mut msgs_off = Vec::new();
        arm_off.take_messages(&mut msgs_off);
        assert!(
            msgs_off.is_empty(),
            "default path must drop real-port boot writes, got {msgs_off:?}"
        );

        let mut arm_on = Arm0::boot_machine_with_options(synthetic_boot_writer(), true)
            .expect("synthetic boot with capture on");
        let mut msgs_on = Vec::new();
        arm_on.take_messages(&mut msgs_on);
        assert_eq!(msgs_on.len(), 1, "expected 1 recalled message: {msgs_on:?}");
        assert_eq!(
            (
                msgs_on[0].path,
                msgs_on[0].comm,
                msgs_on[0].word1,
                msgs_on[0].word2
            ),
            (2, 1, 0x28B8_0BA4, 0xDC00_0000)
        );
    }

    #[test]
    fn boot_with_ignores_process_env_var() {
        // Guard against any regression that re-introduces env-var reading inside Arm0::boot_with.
        let mut m = synthetic_boot_writer();
        let mut arm_off = Arm0::boot_machine_with_options(m, false).unwrap();
        m = synthetic_boot_writer();
        let mut arm_still_off = Arm0::boot_machine_with_options(m, false).unwrap();
        let (mut a, mut b) = (Vec::new(), Vec::new());
        arm_off.take_messages(&mut a);
        arm_still_off.take_messages(&mut b);
        assert!(a.is_empty() && b.is_empty());
        // Verify env parser does not alter Arm0::boot_with's contract (no env read in arm.rs).
        let arm_src = include_str!("arm.rs");
        assert!(
            !arm_src.contains("boot_ports::enabled"),
            "Arm0::boot_with must not read NS4_LLE_BOOT_PORTS from the environment"
        );
    }
}
