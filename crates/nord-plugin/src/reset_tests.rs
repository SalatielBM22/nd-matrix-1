use crate::NdMatrix1Plugin;
use nih_plug::prelude::Plugin;

#[test]
fn an_activated_plugin_without_a_spare_does_not_build_an_engine() {
    let mut plugin = NdMatrix1Plugin::default();
    let rate = plugin.engine.sample_rate;
    plugin.sample_rate = rate / 2.0; // a rebuild would follow this
    plugin.activated = true;
    plugin.engine_dirty = true;
    plugin.reset();
    assert_eq!(plugin.engine.sample_rate, rate, "no engine was built");
}
