//! Synth engine bay (Violet): 3 layers, live scope, Osc & Filter / Env & LFO / Arp & Gate tabs.

use super::{bay_card, header, layer_controls, spaced_knob_row, sub_panel, zone_and_flags_strip};
use crate::audio::{AudioCommand, AudioHandle, SynthEdit, SynthParam, SynthTarget};
use crate::modern_ui::state::{BrowserScope, ModernUiState, SynthSubTab};
use crate::modern_ui::synth_view::SynthView;
use crate::modern_ui::theme::{
    dim_accent, ACCENT_FX, ACCENT_SYNTH, BG_INSET, BORDER_SUBTLE, TEXT_MUTED,
};
use crate::modern_ui::widgets::{
    arc_knob, chip_button, modern_select, power_button, synth_scope, vertical_fader,
};
use crate::modern_ui::zones::Section;
use crate::panel::Stage4PanelState;
use egui::{CornerRadius, Stroke, Ui};
use nord_core::synth::{FilterModel, SynthOscMode};
use nord_core::synth_types::{ArpMode, LfoDestination, LfoShape, NotePriority, VibratoMode};

pub fn render_synth_bay(
    ui: &mut Ui,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
) {
    let morph = modern.morph_assign_source.is_some();
    let sf = modern.kb.focus(Section::Synth);
    let mut v = if sf == 0 {
        SynthView::from_state(state, modern)
    } else {
        modern.synth_view[sf - 1]
    };
    bay_card(ui, ACCENT_SYNTH, |ui| {
        let mut section_on = state.synth_a_active || state.synth_b_active || state.synth_c_active;
        ui.horizontal(|ui| {
            if power_button(ui, &mut section_on, ACCENT_SYNTH).clicked() {
                state.synth_a_active = section_on;
                if !section_on {
                    state.synth_b_active = false;
                    state.synth_c_active = false;
                }
                audio.send_command(AudioCommand::SetLayerActive(4, state.synth_a_active));
                audio.send_command(AudioCommand::SetLayerActive(5, state.synth_b_active));
                audio.send_command(AudioCommand::SetLayerActive(6, state.synth_c_active));
            }
            ui.label(
                egui::RichText::new("SYNTH")
                    .size(10.5)
                    .strong()
                    .color(ACCENT_SYNTH),
            );
            let sname = state
                .sample_name(sf)
                .unwrap_or("Analog Warm Saw")
                .to_owned();
            if header::sound_header(ui, "synth", &sname, ACCENT_SYNTH, |ui| {
                if chip_button(ui, "FX", state.fx_focus == 2, ACCENT_FX).clicked() {
                    crate::modern_ui::fx_modes::leave_modes_and_send(state, audio);
                    state.fx_focus = 2;
                }
                if super::init_chip(ui, audio, Section::Synth, sf, ACCENT_SYNTH) {
                    v = SynthView::default();
                    state.clear_sample_name(sf);
                }
                let synth_solo =
                    (state.synth_a_active || state.synth_b_active || state.synth_c_active)
                        && !state.organ_a_active
                        && !state.organ_b_active
                        && !state.piano_a_active
                        && !state.piano_b_active;
                if chip_button(ui, "S", synth_solo, ACCENT_SYNTH)
                    .on_hover_text("Solo Synth section")
                    .clicked()
                {
                    super::apply_solo(state, audio, Section::Synth);
                }
                if chip_button(ui, "Hold", modern.synth_kb_hold, ACCENT_SYNTH).clicked() {
                    modern.synth_kb_hold = !modern.synth_kb_hold;
                    audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                        SynthTarget::All,
                        SynthParam::KbHold(modern.synth_kb_hold),
                    )));
                }
            }) {
                modern.browser_open = true;
                modern.browser_scope = BrowserScope::Synth;
            }
        });
        ui.separator();

        ui.scope(|ui| {
            if !(state.synth_a_active || state.synth_b_active || state.synth_c_active) {
                ui.multiply_opacity(0.42);
            }
            ui.horizontal_top(|ui| {
                // Left Layer Strip (A/B/C)
                ui.vertical(|ui| {
                    ui.set_width(72.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        for (idx, (lbl, act, lvl)) in [
                            ("A", &mut state.synth_a_active, &mut state.synth_a_level),
                            ("B", &mut state.synth_b_active, &mut state.synth_b_level),
                            ("C", &mut state.synth_c_active, &mut state.synth_c_level),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            ui.vertical(|ui| {
                                if layer_controls(
                                    ui,
                                    lbl,
                                    act,
                                    &mut modern.kb,
                                    Section::Synth,
                                    idx,
                                    ACCENT_SYNTH,
                                ) {
                                    audio.send_command(AudioCommand::SetLayerActive(4 + idx, *act));
                                }
                                if vertical_fader(ui, lvl, ACCENT_SYNTH, 142.0) {
                                    let cmd = match idx {
                                        0 => AudioCommand::SetSynthLevel(*lvl),
                                        1 => AudioCommand::SetSynthBLevel(*lvl),
                                        _ => AudioCommand::SetSynthCLevel(*lvl),
                                    };
                                    audio.send_command(cmd);
                                    modern.dirty = true;
                                }
                            });
                        }
                    });
                    let focus = modern.kb.focus(Section::Synth) as u8;
                    let mut zones = modern.kb.zones(Section::Synth);
                    let mut aux = modern.kb.aux(Section::Synth);
                    let (oct_chg, flags_chg) = zone_and_flags_strip(
                        ui,
                        ACCENT_SYNTH,
                        &mut state.synth_octave,
                        &mut modern.synth_sus,
                        &mut modern.synth_pb,
                        &mut aux,
                        &mut zones,
                        state.split_active,
                    );
                    if oct_chg {
                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                            SynthTarget::Layer(sf as u8),
                            SynthParam::Octave(state.synth_octave),
                        )));
                        modern.dirty = true;
                    }
                    if flags_chg {
                        modern.kb.set_zones(Section::Synth, zones);
                        modern.kb.set_aux(Section::Synth, aux);
                        audio.send_command(AudioCommand::Synth(SynthEdit::Zone {
                            layer: focus,
                            leds: zones,
                        }));
                        audio.send_command(AudioCommand::Synth(SynthEdit::Sustped(
                            modern.synth_sus,
                        )));
                        audio.send_command(AudioCommand::Synth(SynthEdit::Pstick(modern.synth_pb)));
                        audio.send_command(AudioCommand::Synth(SynthEdit::AuxKb {
                            layer: focus,
                            on: aux,
                        }));
                        modern.dirty = true;
                    }
                });

                // Synth Main Content
                ui.vertical(|ui| {
                    let title = format!("{:?} · {:?}", v.osc_mode, state.synth_waveform);
                    synth_scope(ui, v.cutoff, v.resonance, v.detune, &title);

                    // Sub-Tab Switcher
                    ui.horizontal(|ui| {
                        for (lbl, tab) in [
                            ("Osc & Filter", SynthSubTab::OscFilter),
                            ("Env & LFO", SynthSubTab::EnvLfo),
                            ("Arp / Gate", SynthSubTab::ArpGate),
                        ] {
                            if chip_button(ui, lbl, modern.synth_sub_tab == tab, ACCENT_SYNTH)
                                .clicked()
                            {
                                modern.synth_sub_tab = tab;
                            }
                        }
                    });

                    match modern.synth_sub_tab {
                        SynthSubTab::OscFilter => {
                            sub_panel(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    for (lbl, m) in [
                                        ("Analog", SynthOscMode::Analog),
                                        ("Wavetbl", SynthOscMode::Wavetable),
                                        ("FM", SynthOscMode::Fm),
                                        ("Sample", SynthOscMode::Sample),
                                    ] {
                                        if chip_button(ui, lbl, v.osc_mode == m, ACCENT_SYNTH)
                                            .clicked()
                                        {
                                            v.osc_mode = m;
                                            audio.send_command(AudioCommand::Synth(
                                                SynthEdit::Param(
                                                    SynthTarget::Layer(sf as u8),
                                                    SynthParam::OscMode(m),
                                                ),
                                            ));
                                            modern.dirty = true;
                                        }
                                    }
                                });
                                ui.horizontal(|ui| {
                                    if arc_knob(
                                        ui,
                                        "Detune",
                                        &mut v.detune,
                                        0.0,
                                        1.0,
                                        0.2,
                                        "%",
                                        ACCENT_SYNTH,
                                        28.0,
                                        morph,
                                    ) {
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(sf as u8),
                                            SynthParam::Detune(v.detune),
                                        )));
                                        modern.dirty = true;
                                    }
                                    if arc_knob(
                                        ui,
                                        "Drive",
                                        &mut v.drive,
                                        0.0,
                                        1.0,
                                        0.15,
                                        "%",
                                        ACCENT_SYNTH,
                                        28.0,
                                        false,
                                    ) {
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(sf as u8),
                                            SynthParam::FilterDrive(v.drive),
                                        )));
                                        modern.dirty = true;
                                    }
                                    ui.vertical(|ui| {
                                        ui.label(
                                            egui::RichText::new("VIB / PRIO")
                                                .size(8.5)
                                                .strong()
                                                .color(TEXT_MUTED),
                                        );
                                        const VIB_OPTS: [(&str, usize); 4] = [
                                            ("Vib: Off", 0),
                                            ("Vib: Wheel", 1),
                                            ("Vib: AT", 2),
                                            ("Vib: Delay", 3),
                                        ];
                                        const VIB_MODES: [VibratoMode; 4] = [
                                            VibratoMode::Off,
                                            VibratoMode::Wheel,
                                            VibratoMode::Aftertouch,
                                            VibratoMode::Delay,
                                        ];
                                        if modern_select(
                                            ui,
                                            "modern_synth_vib",
                                            &mut v.tabs.vibrato_idx,
                                            &VIB_OPTS,
                                            102.0,
                                            ACCENT_SYNTH,
                                        ) {
                                            audio.send_command(AudioCommand::Synth(
                                                SynthEdit::Param(
                                                    SynthTarget::Layer(sf as u8),
                                                    SynthParam::VibratoMode(
                                                        VIB_MODES[v.tabs.vibrato_idx],
                                                    ),
                                                ),
                                            ));
                                        }
                                        ui.add_space(2.0);
                                        const PRIO_OPTS: [(&str, usize); 3] = [
                                            ("Prio: Last", 0),
                                            ("Prio: Low", 1),
                                            ("Prio: High", 2),
                                        ];
                                        const PRIO_MODES: [NotePriority; 3] =
                                            [NotePriority::Off, NotePriority::Lo, NotePriority::Hi];
                                        if modern_select(
                                            ui,
                                            "modern_synth_prio",
                                            &mut v.tabs.priority_idx,
                                            &PRIO_OPTS,
                                            102.0,
                                            ACCENT_SYNTH,
                                        ) {
                                            audio.send_command(AudioCommand::Synth(
                                                SynthEdit::Param(
                                                    SynthTarget::Layer(sf as u8),
                                                    SynthParam::Priority(
                                                        PRIO_MODES[v.tabs.priority_idx],
                                                    ),
                                                ),
                                            ));
                                        }
                                    });
                                });
                            });

                            sub_panel(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        egui::RichText::new("FILTER")
                                            .size(9.0)
                                            .strong()
                                            .color(TEXT_MUTED),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            for (lbl, fm) in [
                                                ("HP", FilterModel::HighPass),
                                                ("BP", FilterModel::BandPass),
                                                ("Ladder", FilterModel::Ladder24),
                                                ("LP24", FilterModel::Lp24),
                                                ("LP12", FilterModel::Lp12),
                                            ] {
                                                if chip_button(
                                                    ui,
                                                    lbl,
                                                    v.filter_model == fm,
                                                    ACCENT_SYNTH,
                                                )
                                                .clicked()
                                                {
                                                    v.filter_model = fm;
                                                    audio.send_command(AudioCommand::Synth(
                                                        SynthEdit::Param(
                                                            SynthTarget::Layer(sf as u8),
                                                            SynthParam::FilterModel(fm),
                                                        ),
                                                    ));
                                                    modern.dirty = true;
                                                }
                                            }
                                        },
                                    );
                                });
                                ui.add_space(6.0);
                                spaced_knob_row(ui, 3, 50.0, |ui| {
                                    if arc_knob(
                                        ui,
                                        "Cutoff",
                                        &mut v.cutoff,
                                        20.0,
                                        20000.0,
                                        8000.0,
                                        "Hz",
                                        ACCENT_SYNTH,
                                        30.0,
                                        morph,
                                    ) {
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(sf as u8),
                                            SynthParam::Cutoff(v.cutoff),
                                        )));
                                        modern.dirty = true;
                                    }
                                    if arc_knob(
                                        ui,
                                        "Res",
                                        &mut v.resonance,
                                        0.0,
                                        1.0,
                                        0.28,
                                        "%",
                                        ACCENT_SYNTH,
                                        30.0,
                                        morph,
                                    ) {
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(sf as u8),
                                            SynthParam::Resonance(v.resonance),
                                        )));
                                        modern.dirty = true;
                                    }
                                    if arc_knob(
                                        ui,
                                        "Osc Env",
                                        &mut v.tabs.osc_env_amt,
                                        -1.0,
                                        1.0,
                                        0.18,
                                        "%",
                                        ACCENT_SYNTH,
                                        30.0,
                                        morph,
                                    ) {
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(sf as u8),
                                            SynthParam::OscEnvAmount(v.tabs.osc_env_amt),
                                        )));
                                        modern.dirty = true;
                                    }
                                });
                            });
                        }
                        SynthSubTab::EnvLfo => {
                            sub_panel(ui, |ui| {
                                ui.label(
                                    egui::RichText::new("AMP & MOD ENVELOPES")
                                        .size(8.5)
                                        .strong()
                                        .color(TEXT_MUTED),
                                );
                                ui.horizontal(|ui| {
                                    if arc_knob(
                                        ui,
                                        "Amp A",
                                        &mut v.attack,
                                        0.0,
                                        1.0,
                                        0.05,
                                        "%",
                                        ACCENT_SYNTH,
                                        25.0,
                                        false,
                                    ) {
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(sf as u8),
                                            SynthParam::AmpAttack(v.attack),
                                        )));
                                        modern.dirty = true;
                                    }
                                    if arc_knob(
                                        ui,
                                        "Amp D",
                                        &mut v.decay,
                                        0.0,
                                        1.0,
                                        0.45,
                                        "%",
                                        ACCENT_SYNTH,
                                        25.0,
                                        false,
                                    ) {
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(sf as u8),
                                            SynthParam::AmpDecay(v.decay),
                                        )));
                                        modern.dirty = true;
                                    }
                                    if arc_knob(
                                        ui,
                                        "Amp R",
                                        &mut v.release,
                                        0.0,
                                        1.0,
                                        0.35,
                                        "%",
                                        ACCENT_SYNTH,
                                        25.0,
                                        false,
                                    ) {
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(sf as u8),
                                            SynthParam::AmpRelease(v.release),
                                        )));
                                        modern.dirty = true;
                                    }
                                    if arc_knob(
                                        ui,
                                        "Mod A",
                                        &mut v.tabs.mod_atk,
                                        0.0,
                                        1.0,
                                        0.08,
                                        "%",
                                        ACCENT_SYNTH,
                                        25.0,
                                        false,
                                    ) {
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(sf as u8),
                                            SynthParam::OscEnvAttack(v.tabs.mod_atk),
                                        )));
                                        modern.dirty = true;
                                    }
                                    if arc_knob(
                                        ui,
                                        "Mod D",
                                        &mut v.tabs.mod_dec,
                                        0.0,
                                        1.0,
                                        0.50,
                                        "%",
                                        ACCENT_SYNTH,
                                        25.0,
                                        false,
                                    ) {
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(sf as u8),
                                            SynthParam::OscEnvDecay(v.tabs.mod_dec),
                                        )));
                                        modern.dirty = true;
                                    }
                                });
                            });
                            sub_panel(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        egui::RichText::new("LFO")
                                            .size(8.5)
                                            .strong()
                                            .color(TEXT_MUTED),
                                    );
                                    let shapes = [
                                        ("Tri", LfoShape::Triangle),
                                        ("Saw", LfoShape::Saw),
                                        ("Sqr", LfoShape::Square),
                                        ("S&H", LfoShape::SampleAndHold),
                                    ];
                                    for (i, (lbl, shp)) in shapes.iter().enumerate() {
                                        if chip_button(
                                            ui,
                                            lbl,
                                            v.tabs.lfo_shape_idx == i,
                                            ACCENT_SYNTH,
                                        )
                                        .clicked()
                                        {
                                            v.tabs.lfo_shape_idx = i;
                                            audio.send_command(AudioCommand::Synth(
                                                SynthEdit::Param(
                                                    SynthTarget::Layer(sf as u8),
                                                    SynthParam::LfoShape(*shp),
                                                ),
                                            ));
                                        }
                                    }
                                    let dests = [
                                        ("Flt", LfoDestination::FilterCutoff),
                                        ("Osc", LfoDestination::OscPitch),
                                        ("Ctrl", LfoDestination::OscCtrl),
                                    ];
                                    for (i, (lbl, dst)) in dests.iter().enumerate() {
                                        if chip_button(
                                            ui,
                                            lbl,
                                            v.tabs.lfo_dest_idx == i,
                                            ACCENT_SYNTH,
                                        )
                                        .clicked()
                                        {
                                            v.tabs.lfo_dest_idx = i;
                                            audio.send_command(AudioCommand::Synth(
                                                SynthEdit::Param(
                                                    SynthTarget::Layer(sf as u8),
                                                    SynthParam::LfoDest(*dst),
                                                ),
                                            ));
                                        }
                                    }
                                    if chip_button(ui, "Sync", v.tabs.lfo_sync, ACCENT_SYNTH)
                                        .clicked()
                                    {
                                        v.tabs.lfo_sync = !v.tabs.lfo_sync;
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(sf as u8),
                                            SynthParam::LfoClockSync(v.tabs.lfo_sync),
                                        )));
                                    }
                                });
                                ui.horizontal(|ui| {
                                    if arc_knob(
                                        ui,
                                        "Rate",
                                        &mut v.tabs.lfo_rate,
                                        0.0,
                                        1.0,
                                        0.42,
                                        "%",
                                        ACCENT_SYNTH,
                                        24.0,
                                        morph,
                                    ) {
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(sf as u8),
                                            SynthParam::LfoRate(0.1 + v.tabs.lfo_rate * 19.9),
                                        )));
                                        modern.dirty = true;
                                    }
                                    if arc_knob(
                                        ui,
                                        "Amt",
                                        &mut v.tabs.lfo_amt,
                                        0.0,
                                        1.0,
                                        0.22,
                                        "%",
                                        ACCENT_SYNTH,
                                        24.0,
                                        morph,
                                    ) {
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(sf as u8),
                                            SynthParam::LfoAmount(v.tabs.lfo_amt),
                                        )));
                                        modern.dirty = true;
                                    }
                                    if chip_button(
                                        ui,
                                        "Env->Pitch",
                                        v.tabs.mod_to_pitch,
                                        ACCENT_SYNTH,
                                    )
                                    .clicked()
                                    {
                                        v.tabs.mod_to_pitch = !v.tabs.mod_to_pitch;
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(sf as u8),
                                            SynthParam::OscEnvToPitch(v.tabs.mod_to_pitch),
                                        )));
                                    }
                                });
                            });
                        }
                        SynthSubTab::ArpGate => {
                            sub_panel(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    if chip_button(ui, "Run", v.tabs.arp_run, ACCENT_SYNTH)
                                        .clicked()
                                    {
                                        v.tabs.arp_run = !v.tabs.arp_run;
                                        let mode = if v.tabs.arp_run {
                                            ArpMode::Up
                                        } else {
                                            ArpMode::Off
                                        };
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(sf as u8),
                                            SynthParam::ArpMode(mode),
                                        )));
                                    }
                                    if chip_button(ui, "KB Sync", v.tabs.arp_kb_sync, ACCENT_SYNTH)
                                        .clicked()
                                    {
                                        v.tabs.arp_kb_sync = !v.tabs.arp_kb_sync;
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(sf as u8),
                                            SynthParam::KbSync(v.tabs.arp_kb_sync),
                                        )));
                                    }
                                    if chip_button(ui, "Mst Clk", v.tabs.arp_mst_clk, ACCENT_SYNTH)
                                        .clicked()
                                    {
                                        v.tabs.arp_mst_clk = !v.tabs.arp_mst_clk;
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(sf as u8),
                                            SynthParam::ArpClockSync(v.tabs.arp_mst_clk),
                                        )));
                                    }
                                    for oct in 1..=4u8 {
                                        if chip_button(
                                            ui,
                                            &format!("{oct} Oct"),
                                            v.tabs.arp_range_oct == oct,
                                            ACCENT_SYNTH,
                                        )
                                        .clicked()
                                        {
                                            v.tabs.arp_range_oct = oct;
                                            audio.send_command(AudioCommand::Synth(
                                                SynthEdit::Param(
                                                    SynthTarget::Layer(sf as u8),
                                                    SynthParam::ArpRange(oct),
                                                ),
                                            ));
                                        }
                                    }
                                });
                                ui.label(
                                    egui::RichText::new("16-STEP PATTERN / GATE")
                                        .size(8.5)
                                        .strong()
                                        .color(TEXT_MUTED),
                                );
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    for step in &mut modern.arp_steps {
                                        let fill = if *step {
                                            dim_accent(ACCENT_SYNTH, 120)
                                        } else {
                                            BG_INSET
                                        };
                                        let stroke =
                                            if *step { ACCENT_SYNTH } else { BORDER_SUBTLE };
                                        if ui
                                            .add_sized(
                                                [14.0, 22.0],
                                                egui::Button::new("")
                                                    .fill(fill)
                                                    .stroke(Stroke::new(1.0_f32, stroke))
                                                    .corner_radius(CornerRadius::same(3)),
                                            )
                                            .clicked()
                                        {
                                            *step = !*step;
                                            audio.send_command(AudioCommand::Synth(
                                                SynthEdit::Param(
                                                    SynthTarget::Layer(sf as u8),
                                                    SynthParam::PatternOn(true),
                                                ),
                                            ));
                                        }
                                    }
                                });
                            });
                        }
                    }
                });
            });
        });
    });
    if sf == 0 {
        v.store(state, modern);
    } else {
        modern.synth_view[sf - 1] = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synth_bay_renders_all_subtabs_cleanly() {
        let ctx = egui::Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut state = Stage4PanelState::default();
        let mut modern = ModernUiState::new(true);
        for tab in [
            SynthSubTab::OscFilter,
            SynthSubTab::EnvLfo,
            SynthSubTab::ArpGate,
        ] {
            modern.synth_sub_tab = tab;
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    render_synth_bay(ui, &mut state, &mut modern, &audio);
                });
            });
        }
    }
}
