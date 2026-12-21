//! Native stages between the layer output and the Main pair: the layer fader, unity words and the
//! default master compressor (1.0375 below envelope 0.5, compression above, `fx/master.rs`).
//! Evidence: `docs/research/absolute-level-chain.md` s3.

use super::*;

/// With the defaults program gain, volume pedal and output trim are all unity, so the native
/// render sits on the DAC-fraction scale of the voice and has no analogue of the LLE FX1 gain
/// (0.1513) or DAC 2x. This does not prove unity through the master bus: the default
/// `MasterBus` compressor (amount 0.25) adds 1.0375 below envelope 0.5 and compresses above.
#[test]
fn default_program_gain_volume_and_trim_words_are_unity() {
    let e = Stage4Engine::new(48_000.0);
    assert_eq!(e.program_gain, 1.0);
    assert_eq!(e.pedals.volume_gain(), 1.0);
    assert_eq!(e.output_routing.trim_gains(), [1.0; 4]);
    assert!(
        e.synth_layer_law,
        "the synth fader is the squared firmware law"
    );
}

/// Full-scale synth fader (127) leaves the layer unscaled: law and linear coincide at 1.0, so any
/// native-vs-LLE gap at unity fader cannot come from the fader stage.
#[test]
fn unity_fader_is_unscaled_in_both_laws() {
    use crate::piano::downstream::layer_gain;
    assert_eq!(layer_gain(1.0, true), 1.0);
    assert_eq!(layer_gain(1.0, false), 1.0);
}
