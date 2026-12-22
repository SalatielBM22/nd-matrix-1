//! Opt-in program effect (reverb) for the unified engine (D455): the three pieces the firmware
//! needs before it installs an effect stage in FX core 1, behind one switch. Default off: nothing
//! here runs unless the caller asks for it.
//!
//! 1. Pool sizes and reverb line lengths served from the DSP boot images ([`crate::boot_pools`]).
//! 2. The stage pumps run from tick [`PUMP_AT`] every [`PUMP_EVERY`] ticks
//!    ([`crate::fx_install_at`]), because after the boot nothing in `Arm0` schedules them
//!    (`docs/research/lle-fx-stage-install.md` rounds 3 and 4).
//! 3. For a wet run, `kRvbType` delivered to the FX units of FX core 1 ([`FX1_UNITS`],
//!    [`crate::fx_unit_edit`]). The organ units are on PNO core 1 and the other units on FX core 2,
//!    so they are left alone: the tone chips render as in the dry run.
//!
//! The dry run does 1 and 2 only, so dry against wet differs by the edit alone
//! (`docs/research/lle-engine-fx-effect.md`).

use crate::arm::Arm0;
use crate::fx_install_at::{FxInstallAt, HasMachine};
use crate::fx_unit_edit::Edit;
use crate::load::Images;
use nord_arm::machine::Machine;

/// VERIFIED (`docs/research/arm-edit-params.csv`, `Edt_Effects_kRvbType`; delivery run in
/// `docs/research/lle-program-reverb.md` s1).
pub const RVB_TYPE_ID: u32 = 0x1BA;
/// ASSUMED: highest `kRvbType` accepted; `docs/research/fx-contexts.md` s4 lists types 0..=11.
pub const RVB_TYPE_MAX: u32 = 11;
/// ASSUMED: first ARM tick of the pump run (after the recall), the value of the golden runs
/// (`docs/research/lle-fx-stage-install.md` round 14). The effect is measured after it.
pub const PUMP_AT: u64 = 1000;
/// ASSUMED: ARM ticks between pump runs, as in the golden runs.
pub const PUMP_EVERY: u64 = 50;

/// VERIFIED (`docs/research/fx-contexts.md` s2): the unit indices `L` whose state rows are on FX
/// core 1. L3 and L9 are the organ units (PNO core 1), L6, L7, L8, L10 and L11 are FX core 2.
pub const FX1_UNITS: [u32; 5] = [0, 1, 2, 4, 5];

/// What the opt-in effect does: `None` installs and runs the pumps only (the dry reference),
/// `Some(t)` also selects reverb type `t`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FxEffect {
    pub reverb_type: Option<u32>,
}

impl FxEffect {
    /// Parses `off` (dry reference) or a reverb type `0..=11`.
    pub fn parse(v: &str) -> Result<Self, String> {
        if v == "off" {
            return Ok(Self { reverb_type: None });
        }
        match v.parse::<u32>() {
            Ok(t) if t <= RVB_TYPE_MAX => Ok(Self {
                reverb_type: Some(t),
            }),
            _ => Err(format!("{v:?}: expected off or 0..={RVB_TYPE_MAX}")),
        }
    }

    /// The edits dispatched to the FX units at [`PUMP_AT`].
    pub fn edits(self) -> Vec<Edit> {
        self.reverb_type
            .map(|value| Edit {
                id: RVB_TYPE_ID,
                value,
            })
            .into_iter()
            .collect()
    }

    /// To call on the machine before its boot. An image whose pool read site is not known is an
    /// error: without the pools the pumps skip every task and the effect would silently be absent.
    pub fn prepare_boot(self, m: &mut Machine, images: &Images) -> Result<(), String> {
        if crate::boot_pools::install(m, crate::boot_pools::pool_dm(images)) {
            Ok(())
        } else {
            Err("the FX effect needs the v1.66 ARM image (pool count read site not found)".into())
        }
    }

    /// The booted host with the pump run (and, for a wet run, the edit) added.
    pub fn wrap<H: crate::arm::ArmHost + HasMachine>(self, arm: H) -> FxInstallAt<H> {
        FxInstallAt::new(arm, PUMP_AT, PUMP_EVERY)
            .with_edits(self.edits())
            .with_edit_units(&FX1_UNITS)
    }
}

/// [`FxEffect::wrap`] of an [`Arm0`], the host `lle_engine_run` boots.
pub type FxArm0 = FxInstallAt<Arm0>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_is_the_dry_reference_and_a_type_adds_one_reverb_edit() {
        assert!(FxEffect::parse("off").unwrap().edits().is_empty());
        assert_eq!(
            FxEffect::parse("10").unwrap().edits(),
            vec![Edit {
                id: 0x1BA,
                value: 10
            }]
        );
    }

    #[test]
    fn a_type_out_of_range_or_junk_is_refused() {
        for bad in ["12", "-1", "hall", ""] {
            assert!(FxEffect::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_image_without_the_pool_read_site_is_an_error_not_a_silent_dry_run() {
        let mut m = Machine::new();
        let images = Images {
            arm: None,
            chips: vec![],
            missing: vec![],
        };
        let e = FxEffect { reverb_type: None }
            .prepare_boot(&mut m, &images)
            .unwrap_err();
        assert!(e.contains("v1.66"), "{e}");
        assert!(m.pool_dm.is_none());
    }
}
