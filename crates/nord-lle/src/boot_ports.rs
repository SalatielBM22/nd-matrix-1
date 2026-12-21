//! Opt-in capture of the ARM's real EMIFA DSP port writes during `Arm0` boot
//! (`NS4_LLE_BOOT_PORTS=1` or `lle_engine_run --keep-boot-ports`).
//!
//! During `Machine::boot_system` the firmware recalls the stored program from EEPROM and sends
//! synth cutoff and envelope words (`0xC011BA3C -> 0xC011BD60..84 -> 0xC0017088`) to the real
//! EMIFA ports (`REAL_PORTS` in `nord_arm::machine::sysbus`). `Arm0::from_booted` installs the
//! harness fake ports after boot, and without `SysBus::capture_real_ports()` enabled before
//! `boot_system()` those boot-recall words never enter `SysBus::messages`.
//!
//! Default is OFF so existing golden digests and renders (which replay recorded boot logs) stay
//! bit-identical.

/// Environment variable that enables capturing real-port writes during `Arm0::boot_with`.
pub const BOOT_PORTS_ENV: &str = "NS4_LLE_BOOT_PORTS";

/// Pure parser for [`BOOT_PORTS_ENV`]: any non-empty value other than `"0"` enables capture.
pub fn parse_env(value: Option<&str>) -> bool {
    matches!(value, Some(v) if !v.is_empty() && v != "0")
}

/// True when [`BOOT_PORTS_ENV`] is set to a non-empty value other than `"0"`.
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
    fn synthetic_boot_writer(capture: bool) -> Machine {
        let mut m = Machine::new();
        m.bus.mem.map(LOAD_BASE, 0x10_0000);
        m.bus.mem.map(0xBFFE_0000, 0x0020_0000); // stack
        let start = LOAD_BASE + 0x1000;
        let stop = LOAD_BASE + 0x1040;
        m.layout.app_thunk = start;
        m.layout.main_loop = stop;
        // Literal pool right after the loop.
        let lit_port = LOAD_BASE + 0x1080;
        let lit_w1 = LOAD_BASE + 0x1084;
        let lit_w2 = LOAD_BASE + 0x1088;
        m.bus.mem.write32(lit_port, 0x6200_4014);
        m.bus.mem.write32(lit_w1, 0x28B8_0BA4);
        m.bus.mem.write32(lit_w2, 0xDC00_0000);
        // ARM instructions at `start`:
        //   ldr r0, [pc, #(lit_port - (start + 8))]
        //   ldr r1, [pc, #(lit_w1 - (start + 12))]
        //   str r1, [r0]
        //   mov r1, #0
        //   str r1, [r0]
        //   ldr r1, [pc, #(lit_w2 - (start + 28))]
        //   str r1, [r0]
        //   b stop
        let code: [u32; 8] = [
            0xE59F_0078, // ldr r0, [pc, #0x78] -> 0x1080
            0xE59F_1078, // ldr r1, [pc, #0x78] -> 0x1084
            0xE580_1000, // str r1, [r0]
            0xE3A0_1000, // mov r1, #0
            0xE580_1000, // str r1, [r0]
            0xE59F_106C, // ldr r1, [pc, #0x6C] -> 0x1088
            0xE580_1000, // str r1, [r0]
            0xEA00_0007, // b +0x1C -> 0x1040 (from 0x101C + 8 = 0x1024 + 0x1C = 0x1040)
        ];
        for (i, insn) in code.iter().enumerate() {
            m.bus.mem.write32(start + 4 * i as u32, *insn);
        }
        m.bus.mem.write32(stop, 0xEAFF_FFFE); // b .
        if capture {
            m.bus.capture_real_ports();
        }
        m
    }

    #[test]
    fn env_flag_defaults_off_and_rejects_empty_or_zero() {
        assert!(!parse_env(None));
        assert!(!parse_env(Some("")));
        assert!(!parse_env(Some("0")));
        assert!(parse_env(Some("1")));
        assert!(parse_env(Some("yes")));
    }

    #[test]
    fn default_boot_drops_real_port_recall_words_and_opt_in_keeps_them() {
        let mut m_off = synthetic_boot_writer(false);
        let (n_off, _, s_off) = m_off.boot_system(1000, &mut Default::default());
        assert_eq!(s_off, nord_arm::machine::Stop::StopPc);
        let mut arm_off = Arm0::from_booted(m_off, n_off);
        let mut msgs_off = Vec::new();
        arm_off.take_messages(&mut msgs_off);
        assert!(
            msgs_off.is_empty(),
            "default path must drop real-port boot writes, got {msgs_off:?}"
        );

        let mut m_on = synthetic_boot_writer(true);
        let (n_on, _, s_on) = m_on.boot_system(1000, &mut Default::default());
        assert_eq!(s_on, nord_arm::machine::Stop::StopPc);
        let mut arm_on = Arm0::from_booted(m_on, n_on);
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
}
