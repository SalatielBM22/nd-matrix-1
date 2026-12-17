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

/// Compact dropdown + Rescan control for choosing an independent audio output device (#739).
pub fn show_selector(ui: &mut egui::Ui, id_salt: &str, devices: &AudioDevices) -> Option<String> {
    let v = devices.snapshot();
    let shown = match (&v.choice, &v.active) {
        (AudioDeviceChoice::SystemDefault, Some(a)) => format!("System Default ({a})"),
        (AudioDeviceChoice::SystemDefault, None) => "System Default".to_string(),
        (AudioDeviceChoice::Named(n), _) => n.clone(),
    };
    let mut switched_to = None;
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt(id_salt)
            .width(210.0)
            .selected_text(shown)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(
                        matches!(v.choice, AudioDeviceChoice::SystemDefault),
                        "System Default",
                    )
                    .clicked()
                {
                    devices.select(AudioDeviceChoice::SystemDefault);
                    switched_to = Some("System Default".to_string());
                }
                for name in &v.names {
                    let selected = matches!(&v.choice, AudioDeviceChoice::Named(n) if n == name);
                    if ui.selectable_label(selected, name).clicked() {
                        devices.select(AudioDeviceChoice::Named(name.clone()));
                        switched_to = Some(name.clone());
                    }
                }
            });
        if ui
            .small_button("Rescan")
            .on_hover_text("Re-scan connected & virtual audio output devices")
            .clicked()
        {
            devices.rescan();
        }
    });
    if !v.status.is_empty() {
        ui.label(
            egui::RichText::new(&v.status)
                .size(9.0)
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
