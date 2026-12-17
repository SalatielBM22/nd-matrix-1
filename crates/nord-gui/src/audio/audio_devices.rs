//! Audio output device list and independent per-app selection (#739).
//!
//! Mirrors `midi_ports.rs`: the CPAL audio thread (`io.rs`) owns the output stream. The GUI reads
//! a snapshot of available output device names and requests a rescan or device switch through a
//! channel; no lock is ever taken on the real-time audio callback thread.

use crossbeam_channel::{unbounded, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// Which audio output device the standalone audio thread should open.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum AudioDeviceChoice {
    /// Use the operating system's default output device.
    #[default]
    SystemDefault,
    /// Open a specific output device by name, independent of the OS system default.
    Named(String),
}

/// Request from the GUI to the CPAL audio host thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioDeviceCtl {
    /// Re-enumerate connected and virtual audio output devices.
    Rescan,
    /// Switch to the requested audio output device.
    Select(AudioDeviceChoice),
}

/// Snapshot published for the GUI.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AudioDevicesView {
    pub names: Vec<String>,
    pub choice: AudioDeviceChoice,
    /// Name of the currently open output device, if any.
    pub active: Option<String>,
    /// Error or status note (empty when running cleanly).
    pub status: String,
}

/// Picks the index in `names` matching `choice`, if any.
pub fn pick_device_index(names: &[String], choice: &AudioDeviceChoice) -> Option<usize> {
    match choice {
        AudioDeviceChoice::SystemDefault => None,
        AudioDeviceChoice::Named(target) => names.iter().position(|n| n == target),
    }
}

/// Cloneable GUI side of the audio output device list.
#[derive(Clone)]
pub struct AudioDevices {
    view: Arc<Mutex<AudioDevicesView>>,
    tx: Sender<AudioDeviceCtl>,
}

/// Audio host thread side of the audio output device list.
pub struct AudioDevicesWorker {
    view: Arc<Mutex<AudioDevicesView>>,
    pub rx: Receiver<AudioDeviceCtl>,
}

/// Creates the paired GUI handle and worker receiver.
pub fn audio_devices() -> (AudioDevices, AudioDevicesWorker) {
    let view = Arc::new(Mutex::new(AudioDevicesView::default()));
    let (tx, rx) = unbounded();
    (
        AudioDevices {
            view: Arc::clone(&view),
            tx,
        },
        AudioDevicesWorker { view, rx },
    )
}

impl AudioDevices {
    pub fn snapshot(&self) -> AudioDevicesView {
        self.view.lock().map(|v| v.clone()).unwrap_or_default()
    }

    pub fn rescan(&self) {
        let _ = self.tx.send(AudioDeviceCtl::Rescan);
    }

    pub fn select(&self, choice: AudioDeviceChoice) {
        if let Ok(mut v) = self.view.lock() {
            v.choice = choice.clone();
        }
        let _ = self.tx.send(AudioDeviceCtl::Select(choice));
    }
}

impl AudioDevicesWorker {
    pub fn publish(
        &self,
        names: Vec<String>,
        choice: AudioDeviceChoice,
        active: Option<String>,
        status: String,
    ) {
        if let Ok(mut v) = self.view.lock() {
            *v = AudioDevicesView {
                names,
                choice,
                active,
                status,
            };
        }
    }
}

/// Sleek HTML-matched dropdown + Rescan control for choosing an independent audio output device (#739).
pub fn show_selector(ui: &mut egui::Ui, id_salt: &str, devices: &AudioDevices) -> Option<String> {
    let v = devices.snapshot();
    let default_label = match &v.active {
        Some(a) => format!("System Default ({a})"),
        None => "System Default".to_string(),
    };
    let mut labels: Vec<&str> = Vec::with_capacity(v.names.len() + 1);
    labels.push(&default_label);
    for n in &v.names {
        labels.push(n.as_str());
    }
    let mut sel_idx: usize = match &v.choice {
        AudioDeviceChoice::SystemDefault => 0,
        AudioDeviceChoice::Named(name) => v
            .names
            .iter()
            .position(|n| n == name)
            .map(|i| i + 1)
            .unwrap_or(0),
    };
    let opts: Vec<(&str, usize)> = labels.iter().enumerate().map(|(i, s)| (*s, i)).collect();
    let mut switched_to = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let sel_w = (ui.available_width() - 88.0).clamp(180.0, 340.0);
        if crate::modern_ui::widgets::modern_select(
            ui,
            id_salt,
            &mut sel_idx,
            &opts,
            sel_w,
            crate::modern_ui::theme::ACCENT_PIANO,
        ) {
            if sel_idx == 0 {
                devices.select(AudioDeviceChoice::SystemDefault);
                switched_to = Some("System Default".to_string());
            } else if let Some(name) = v.names.get(sel_idx - 1) {
                devices.select(AudioDeviceChoice::Named(name.clone()));
                switched_to = Some(name.clone());
            }
        }
        if ui
            .add_sized(
                [74.0, 24.0],
                egui::Button::new(
                    egui::RichText::new("Rescan")
                        .size(10.5)
                        .color(crate::modern_ui::theme::TEXT_PRIMARY),
                )
                .fill(crate::modern_ui::theme::BG_SURFACE_2)
                .stroke(egui::Stroke::new(
                    1.0_f32,
                    crate::modern_ui::theme::BORDER_STRONG,
                ))
                .corner_radius(egui::CornerRadius::same(5)),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Re-scan connected & virtual audio output devices")
            .clicked()
        {
            devices.rescan();
        }
    });
    if !v.status.is_empty() {
        ui.label(
            egui::RichText::new(&v.status)
                .size(9.5)
                .color(egui::Color32::from_rgb(251, 191, 36)),
        );
    }
    switched_to
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_device_index_resolves_named_and_default() {
        let names = vec![
            "Built-in Speakers".to_string(),
            "BlackHole 2ch".to_string(),
            "Focusrite Scarlett".to_string(),
        ];
        assert_eq!(
            pick_device_index(&names, &AudioDeviceChoice::SystemDefault),
            None
        );
        assert_eq!(
            pick_device_index(&names, &AudioDeviceChoice::Named("BlackHole 2ch".into())),
            Some(1)
        );
        assert_eq!(
            pick_device_index(&names, &AudioDeviceChoice::Named("Missing".into())),
            None
        );
    }

    #[test]
    fn select_and_rescan_queue_commands_and_publish_snapshot() {
        let (gui, worker) = audio_devices();
        worker.publish(
            vec!["Scarlett".into(), "BlackHole 2ch".into()],
            AudioDeviceChoice::SystemDefault,
            Some("Scarlett".into()),
            String::new(),
        );
        assert_eq!(gui.snapshot().names.len(), 2);

        gui.select(AudioDeviceChoice::Named("BlackHole 2ch".into()));
        assert_eq!(
            worker.rx.try_recv().unwrap(),
            AudioDeviceCtl::Select(AudioDeviceChoice::Named("BlackHole 2ch".into()))
        );
        gui.rescan();
        assert_eq!(worker.rx.try_recv().unwrap(), AudioDeviceCtl::Rescan);
    }
}
