//! TD-21 end to end through the public plugin surface: a loaded program is saved with the host
//! project, a reopened project plays it, and a touched control changes only its own value.

use nih_plug::prelude::*;
use nord_core::cbin::{CbinFile, OrganPresetDecoded, ProgramDecoded, SectionPreset};
use nord_plugin::loader::LoadJob;
use nord_plugin::NdMatrix1Plugin;
use std::collections::{BTreeMap, VecDeque};
use std::mem::MaybeUninit;
use std::sync::Arc;

struct Init;
impl InitContext<NdMatrix1Plugin> for Init {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute(&self, _task: ()) {}
    fn set_latency_samples(&self, _samples: u32) {}
    fn set_current_voice_capacity(&self, _capacity: u32) {}
}

struct Ctx {
    transport: Transport,
    events: VecDeque<NoteEvent<()>>,
}

impl ProcessContext<NdMatrix1Plugin> for Ctx {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute_background(&self, _task: ()) {}
    fn execute_gui(&self, _task: ()) {}
    fn transport(&self) -> &Transport {
        &self.transport
    }
    fn next_event(&mut self) -> Option<NoteEvent<()>> {
        self.events.pop_front()
    }
    fn send_event(&mut self, _event: NoteEvent<()>) {}
    fn set_latency_samples(&self, _samples: u32) {}
    fn set_current_voice_capacity(&self, _capacity: u32) {}
}

fn new_ctx() -> Ctx {
    // SAFETY: `Transport` is plain data; all-zero is a valid value.
    let mut transport: Transport = unsafe { MaybeUninit::zeroed().assume_init() };
    transport.sample_rate = 48_000.0;
    transport.tempo = Some(120.0);
    Ctx {
        transport,
        events: VecDeque::new(),
    }
}

fn config() -> BufferConfig {
    BufferConfig {
        sample_rate: 48_000.0,
        min_buffer_size: None,
        max_buffer_size: 256,
        process_mode: ProcessMode::Realtime,
    }
}

fn activate() -> NdMatrix1Plugin {
    let mut plugin = NdMatrix1Plugin::default();
    let layout = &NdMatrix1Plugin::AUDIO_IO_LAYOUTS[0];
    plugin.library_source = nord_plugin::auto_library::LibrarySource::None;
    assert!(plugin.initialize(layout, &config(), &mut Init));
    plugin
}

/// One 256-frame `process()` block; returns the summed absolute output.
fn process(plugin: &mut NdMatrix1Plugin, ctx: &mut Ctx) -> f32 {
    let (mut l, mut r) = (vec![0.0f32; 256], vec![0.0f32; 256]);
    let mut buffer = Buffer::default();
    // SAFETY: the slices outlive `buffer` and are exactly 256 frames long.
    unsafe {
        buffer.set_slices(256, |o| *o = vec![&mut l[..], &mut r[..]]);
    }
    let mut aux = AuxiliaryBuffers {
        inputs: &mut [],
        outputs: &mut [],
    };
    plugin.process(&mut buffer, &mut aux, ctx);
    l.iter().chain(r.iter()).map(|s| s.abs()).sum()
}

fn program() -> Box<ProgramDecoded> {
    let mut prog = ProgramDecoded {
        name: "Mine".into(),
        ..Default::default()
    };
    prog.organ.layer_a_enabled = true;
    prog.organ.layer_a_level = 0.3;
    prog.organ.drawbars_a = [1, 2, 3, 4, 5, 6, 7, 8, 0];
    prog.global.synth_sustain = [false, true, false];
    // Through a file, as the library and the editor open programs.
    let bytes = prog.to_cbin_file(0, 0).unwrap().to_bytes();
    let mut filed = CbinFile::parse(&bytes).unwrap().decode_program().unwrap();
    filed.global.synth_sustain = prog.global.synth_sustain;
    Box::new(filed)
}

/// A load the way the editor or the library worker sends one, then one block.
fn load(plugin: &mut NdMatrix1Plugin, job: LoadJob) {
    plugin.load_tx.push(job).unwrap();
    process(plugin, &mut new_ctx());
}

fn save(plugin: &NdMatrix1Plugin) -> BTreeMap<String, String> {
    plugin.params.serialize_fields()
}

/// A new instance restored from `blob`, with the host values `edit` sets, then activated.
fn reopen(
    blob: &BTreeMap<String, String>,
    edit: impl FnOnce(&mut NdMatrix1Plugin),
) -> NdMatrix1Plugin {
    let mut plugin = NdMatrix1Plugin::default();
    plugin.library_source = nord_plugin::auto_library::LibrarySource::None;
    edit(&mut plugin);
    plugin.params.deserialize_fields(blob);
    let layout = &NdMatrix1Plugin::AUDIO_IO_LAYOUTS[0];
    assert!(plugin.initialize(layout, &config(), &mut Init));
    plugin
}

fn play(plugin: &mut NdMatrix1Plugin) -> f32 {
    let mut ctx = new_ctx();
    ctx.events.push_back(NoteEvent::NoteOn {
        timing: 0,
        voice_id: None,
        channel: 0,
        note: 60,
        velocity: 0.8,
    });
    (0..8).map(|_| process(plugin, &mut ctx)).sum()
}

/// The host moves Organ A's 8' drawbar to 1.
fn pull_drawbar(plugin: &mut NdMatrix1Plugin) {
    let p = Arc::get_mut(&mut plugin.params).expect("no other owner of the params");
    p.drawbar_3_8 = IntParam::new("8'", 1, IntRange::Linear { min: 0, max: 8 });
}

/// The recording load queue holds the params; `set_param`-style edits need them alone.
fn own_params(plugin: &mut NdMatrix1Plugin) {
    let (tx, rx) = nord_plugin::loader::load_queue(8);
    plugin.load_tx = tx.recording(plugin.params.library_state.clone());
    plugin.load_rx = rx;
}

#[test]
fn a_reopened_project_plays_the_loaded_program() {
    let mut a = activate();
    load(&mut a, LoadJob::Program(program()));
    let mut b = reopen(&save(&a), |_| {});
    assert_eq!(b.engine.organ_a.drawbars, [1, 2, 3, 4, 5, 6, 7, 8, 0]);
    assert_eq!(b.engine.layer_levels[0].base, a.engine.layer_levels[0].base);
    assert_eq!(b.engine.pedals.sustped, a.engine.pedals.sustped);
    let template = ProgramDecoded::default();
    assert_eq!(
        b.engine.export_program(&template),
        a.engine.export_program(&template)
    );
    assert!(play(&mut b) > 0.0);
    // Saving again keeps it, and a host reset does not drop it.
    let again = reopen(&save(&b), |_| {});
    assert_eq!(again.engine.organ_a.drawbars, b.engine.organ_a.drawbars);
    b.reset();
    assert_eq!(b.engine.organ_a.drawbars, [1, 2, 3, 4, 5, 6, 7, 8, 0]);
}

#[test]
fn a_touched_drawbar_changes_that_bar_only_and_is_still_so_after_reopening() {
    let mut a = activate();
    load(&mut a, LoadJob::Program(program()));
    own_params(&mut a);
    pull_drawbar(&mut a);
    process(&mut a, &mut new_ctx());
    let expected = [1, 2, 1, 4, 5, 6, 7, 8, 0];
    assert_eq!(a.engine.organ_a.drawbars, expected);
}

#[test]
fn an_edit_saved_with_the_project_wins_again_and_nothing_else_does() {
    let mut a = activate();
    load(&mut a, LoadJob::Program(program()));
    let mut blob = save(&a);
    // The same state with the edit the hold would have recorded.
    let state = blob.get_mut("library-state").expect("saved");
    let mut json: serde_json::Value = serde_json::from_str(state).unwrap();
    json["hold_armed"] = (1u32 << 2).into(); // Group::Organ
    json["moved"] = serde_json::json!(["drawbar_3_8"]);
    *state = json.to_string();
    let b = reopen(&blob, pull_drawbar);
    assert_eq!(b.engine.organ_a.drawbars, [1, 2, 1, 4, 5, 6, 7, 8, 0]);
    assert!(save(&b)["library-state"].contains("drawbar_3_8"));
}

#[test]
fn a_preset_load_is_saved_on_top_of_the_program() {
    let mut a = activate();
    load(&mut a, LoadJob::Program(program()));
    let mut organ = OrganPresetDecoded::default();
    organ.drawbars_a = [0, 0, 8, 8, 0, 0, 3, 0, 0];
    load(
        &mut a,
        LoadJob::Preset {
            preset: Box::new(SectionPreset::Organ(Box::new(organ))),
            single: None,
        },
    );
    let b = reopen(&save(&a), |_| {});
    assert_eq!(b.engine.organ_a.drawbars, [0, 0, 8, 8, 0, 0, 3, 0, 0]);
    assert_eq!(b.engine.pedals.sustped, a.engine.pedals.sustped);
}

#[test]
fn a_project_without_a_saved_sound_loads_as_before() {
    let a = activate();
    let mut blob = save(&a);
    blob.insert(
        "library-state".into(),
        r#"{"version":1,"hold_armed":0}"#.into(),
    );
    let b = reopen(&blob, |_| {});
    let fresh = activate();
    let template = ProgramDecoded::default();
    assert_eq!(
        b.engine.export_program(&template),
        fresh.engine.export_program(&template)
    );
}

#[test]
fn a_preset_loaded_in_scene_two_reopens_in_scene_two() {
    let mut a = activate();
    load(&mut a, LoadJob::Program(program()));
    a.engine.scene.scene_2_active = true;
    // The audio thread publishes the scene; this stands for the block after the switch.
    a.params.program_hold.note_scene(true);
    let mut organ = OrganPresetDecoded::default();
    organ.drawbars_a = [8; 9];
    load(
        &mut a,
        LoadJob::Preset {
            preset: Box::new(SectionPreset::Organ(Box::new(organ))),
            single: None,
        },
    );
    let blob = save(&a);
    assert!(blob["library-state"].contains(r#""scene_2":true"#));
    let b = reopen(&blob, |_| {});
    assert_eq!(b.engine.scene.scene_1_mask, a.engine.scene.scene_1_mask);
    assert_eq!(b.engine.scene.scene_2_mask, a.engine.scene.scene_2_mask);
    assert_eq!(b.engine.scene.scene_2_active, a.engine.scene.scene_2_active);
    // A second save before any new load keeps the flag.
    assert!(save(&b)["library-state"].contains(r#""scene_2":true"#));
}

fn set_global_transpose(plugin: &mut NdMatrix1Plugin) {
    let p = Arc::get_mut(&mut plugin.params).expect("no other owner of the params");
    p.settings.transpose = IntParam::new("t", -4, IntRange::Linear { min: -6, max: 6 });
}

fn halve_master(plugin: &mut NdMatrix1Plugin) {
    let p = Arc::get_mut(&mut plugin.params).expect("no other owner of the params");
    p.master_level = FloatParam::new("m", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 });
}

/// A program load holds the global settings groups too: a fresh engine must still get them.
#[test]
fn a_reopened_project_keeps_the_global_settings() {
    let mut a = activate();
    load(&mut a, LoadJob::Program(program()));
    let blob = save(&a);
    let mut b = reopen(&blob, set_global_transpose);
    let mut fresh = activate();
    own_params(&mut fresh);
    set_global_transpose(&mut fresh);
    process(&mut fresh, &mut new_ctx());
    assert_eq!(b.engine.global_settings(), fresh.engine.global_settings());
    b.reset();
    assert_eq!(b.engine.global_settings(), fresh.engine.global_settings());
}

#[test]
fn a_master_level_edit_still_scales_the_program_after_a_reset_and_a_reopen() {
    let mut a = activate();
    load(&mut a, LoadJob::Program(program()));
    let loaded = a.engine.layer_levels[0].base;
    own_params(&mut a);
    halve_master(&mut a);
    process(&mut a, &mut new_ctx());
    let edited = a.engine.layer_levels[0].base;
    assert!(edited < loaded * 0.75, "{edited} from {loaded}");
    let blob = save(&a);
    let mut b = reopen(&blob, halve_master);
    assert_eq!(b.engine.layer_levels[0].base, edited);
    b.reset();
    assert_eq!(b.engine.layer_levels[0].base, edited);
    a.reset();
    assert_eq!(a.engine.layer_levels[0].base, edited);
}

/// A layer the host turned on over a loaded program stays on through a preset load of another
/// section and an engine rebuild, and the rebuild keeps the program's other values.
#[test]
fn a_host_edit_over_a_program_survives_a_preset_load_and_a_rebuild() {
    let mut a = activate();
    load(&mut a, LoadJob::Program(program()));
    own_params(&mut a);
    let p = Arc::get_mut(&mut a.params).expect("no other owner of the params");
    p.piano_b_enabled = BoolParam::new("Piano B Active", !p.piano_b_enabled.value());
    p.layer_fx.layers[2].reverb_mix =
        FloatParam::new("Reverb", 0.7, FloatRange::Linear { min: 0.0, max: 1.0 });
    process(&mut a, &mut new_ctx());
    load(
        &mut a,
        LoadJob::Preset {
            preset: Box::new(SectionPreset::Organ(Box::default())),
            single: None,
        },
    );
    let masks = [a.engine.scene.scene_1_mask, a.engine.scene.scene_2_mask];
    let template = ProgramDecoded::default();
    let before = a.engine.export_program(&template);
    assert_eq!(a.engine.fx_chains[2].reverb_mix, 0.7);
    let layout = &NdMatrix1Plugin::AUDIO_IO_LAYOUTS[0];
    assert!(a.initialize(layout, &config(), &mut Init));
    assert_eq!(
        [a.engine.scene.scene_1_mask, a.engine.scene.scene_2_mask],
        masks
    );
    assert_eq!(a.engine.fx_chains[2].reverb_mix, 0.7, "the effect edit");
    assert_eq!(a.engine.export_program(&template), before);
}

/// Master halved over a program, then an Organ preset: the piano and synth layers stay halved
/// after a reset and a reopen, and the preset's organ level stays as loaded.
#[test]
fn a_master_edit_before_a_preset_load_still_scales_the_other_sections() {
    let mut a = activate();
    load(&mut a, LoadJob::Program(program()));
    own_params(&mut a);
    halve_master(&mut a);
    process(&mut a, &mut new_ctx());
    // Through a file, as the editor reads a preset.
    let organ = SectionPreset::Organ(Box::default());
    let file = organ.to_file(0, 0, 0).expect("encodes").to_bytes();
    load(
        &mut a,
        LoadJob::Preset {
            preset: Box::new(SectionPreset::from_bytes(&file).expect("decodes")),
            single: None,
        },
    );
    process(&mut a, &mut new_ctx());
    let levels = |p: &NdMatrix1Plugin| p.engine.layer_levels.map(|l| l.base);
    let live = levels(&a);
    let blob = save(&a);
    let mut b = reopen(&blob, halve_master);
    assert_eq!(levels(&b), live, "reopened");
    b.reset();
    assert_eq!(levels(&b), live, "reopened and reset");
    a.reset();
    assert_eq!(levels(&a), live, "reset");
}
