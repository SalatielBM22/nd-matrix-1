//! A host reset rebuilds the engine; the PED POS the user chose must survive it (issue #929).

use crate::NdMatrix1Plugin;
use nih_plug::prelude::*;
use std::sync::Arc;

#[test]
fn a_host_reset_keeps_the_ped_pos_the_user_chose() {
    // `ped_pos_moved` is event driven, so the rebuilt engine of a reset saw an unchanged host
    // value and kept the default position under the chosen knob.
    let mut plugin = NdMatrix1Plugin::default();
    let p = Arc::get_mut(&mut plugin.params).expect("no editor holds the params");
    p.layer_fx_sharing.layers[2].mod1_ped_pos =
        FloatParam::new("p", 0.9, FloatRange::Linear { min: 0.0, max: 1.0 });
    plugin.params.sync_to_engine(&mut plugin.engine);
    assert_eq!(plugin.engine.fx_chains[2].mod1_ped_pos, 0.9);
    plugin.reset();
    assert_eq!(plugin.engine.fx_chains[2].mod1_ped_pos, 0.9);
}
