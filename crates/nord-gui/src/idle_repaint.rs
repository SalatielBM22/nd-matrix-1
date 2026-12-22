//! Repaint on change for the standalone app (issue #691, D462).
//!
//! egui already repaints on window events and pointer / key input. What it cannot see is state
//! written by other threads: keys held on the MIDI input, the output level the audio callback
//! meters, and the engine's MIDI counter (program changes and pedal steps arrive as MIDI). A
//! watcher thread compares those every [`WATCH_PERIOD`] and requests a frame when one changed.
//! Everything else that moves without input schedules its own wake-up ([`next_wake`]).
//!
//! Nothing here runs on the audio thread.

use crate::audio::meter::AudioMeter;
use crate::telemetry::TelemetryHandle;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// How often the watcher samples the other threads' state.
///
/// ASSUMED: 16 ms, the period of the fixed repaint timer it replaces, so a key played on a MIDI
/// port lights no later than before.
pub const WATCH_PERIOD: Duration = Duration::from_millis(16);

/// Safety-net frame while nothing changes.
///
/// ASSUMED: 1 s bounds how stale anything the watcher does not track (a hot-plugged device name)
/// can be, at about 1/60 of the fixed timer's frame count.
pub const HEARTBEAT: Duration = Duration::from_secs(1);

/// Frame period while the settings drawer (live audio meter read-out) is open.
///
/// ASSUMED: 5 Hz is enough to read block counters.
pub const LIVE_READOUT: Duration = Duration::from_millis(200);

/// Frame period while a background decode runs.
///
/// ASSUMED: 50 ms keeps `Please wait...` followed by the result without a visible delay.
pub const BUSY: Duration = Duration::from_millis(50);

/// Output level below which the top bar meter shows nothing (`modern_ui`, same figure).
pub const AUDIBLE_PEAK: f32 = 0.002;

/// The state other threads write that the UI shows.
#[derive(Clone)]
pub struct Sources {
    pub active_keys: Arc<[AtomicBool; 128]>,
    pub meter: Arc<AudioMeter>,
    pub telemetry: TelemetryHandle,
}

/// What of [`Sources`] changes the picture.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Fingerprint {
    keys: u128,
    audible: bool,
    midi_in: u32,
}

impl Sources {
    pub fn fingerprint(&self) -> Fingerprint {
        let keys = self
            .active_keys
            .iter()
            .enumerate()
            .fold(0_u128, |acc, (i, k)| {
                acc | u128::from(k.load(Ordering::Relaxed)) << i
            });
        Fingerprint {
            keys,
            // The meter animates itself while audible; only the edges need the watcher.
            audible: self.meter.live_peak() > AUDIBLE_PEAK,
            midi_in: self.telemetry.latest().get().map_or(0, |t| t.midi_in_count),
        }
    }
}

/// Requests a frame whenever the fingerprint of the sources moves.
pub struct ChangeDetector {
    sources: Sources,
    last: Fingerprint,
}

impl ChangeDetector {
    pub fn new(sources: Sources) -> Self {
        let last = sources.fingerprint();
        Self { sources, last }
    }

    /// `true` when the picture changed since the previous call.
    pub fn changed(&mut self) -> bool {
        let now = self.sources.fingerprint();
        std::mem::replace(&mut self.last, now) != now
    }
}

/// Stops the watcher thread when dropped.
pub struct Watcher {
    stop: Arc<AtomicBool>,
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Starts the watcher for `ctx`. `None` when the thread cannot be spawned, in which case the
/// caller has to keep a fixed repaint timer.
pub fn watch(sources: Sources, ctx: egui::Context) -> Option<Watcher> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let mut detector = ChangeDetector::new(sources);
    std::thread::Builder::new()
        .name("ndm1-ui-watch".into())
        .spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                std::thread::sleep(WATCH_PERIOD);
                if detector.changed() {
                    ctx.request_repaint();
                }
            }
        })
        .ok()?;
    Some(Watcher { stop })
}

/// What the frame just drawn still has to wait for.
#[derive(Debug, Clone, Copy, Default)]
pub struct FrameNeeds {
    /// A screenshot or a `--program` start-up load counts frames.
    pub every_frame: bool,
    /// A background decode is running.
    pub busy: bool,
    /// A panel with live read-outs is open.
    pub live_readout: bool,
}

/// Delay until the next frame when no input and no change arrives.
pub fn next_wake(needs: FrameNeeds) -> Duration {
    if needs.every_frame {
        WATCH_PERIOD
    } else if needs.busy {
        BUSY
    } else if needs.live_readout {
        LIVE_READOUT
    } else {
        HEARTBEAT
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn sources() -> Sources {
        Sources {
            active_keys: Arc::new(std::array::from_fn(|_| AtomicBool::new(false))),
            meter: Arc::default(),
            telemetry: TelemetryHandle::new(),
        }
    }

    #[test]
    fn keys_level_edges_and_midi_input_are_changes_and_nothing_else_is() {
        let s = sources();
        let mut d = ChangeDetector::new(s.clone());
        assert!(!d.changed(), "idle");

        s.active_keys[127].store(true, Ordering::Relaxed);
        assert!(d.changed(), "key down");
        assert!(!d.changed(), "key still held");
        s.active_keys[127].store(false, Ordering::Relaxed);
        assert!(d.changed(), "key up");

        s.meter.record_peak(0.001);
        assert!(!d.changed(), "below what the meter shows");
        s.meter.record_peak(0.5);
        assert!(d.changed(), "sound starts");
        s.meter.record_peak(0.4);
        assert!(!d.changed(), "the meter animates itself while audible");
        s.meter.record_peak(0.0);
        assert!(d.changed(), "sound ends");

        let mut engine = nord_core::engine::Stage4Engine::new(48_000.0);
        engine.attach_telemetry(s.telemetry.cell());
        engine.publish_telemetry();
        assert!(!d.changed(), "an idle engine publishing is not a change");
        engine.handle_midi(nord_core::midi::MidiEvent::ControlChange {
            channel: 0,
            controller: 1,
            value: 10,
        });
        engine.publish_telemetry();
        assert!(d.changed(), "MIDI input");
    }

    #[test]
    fn the_watcher_requests_a_frame_only_after_a_change() {
        let s = sources();
        let ctx = egui::Context::default();
        let requests = Arc::new(AtomicUsize::new(0));
        let count = requests.clone();
        ctx.set_request_repaint_callback(move |_| {
            count.fetch_add(1, Ordering::SeqCst);
        });
        let watcher = watch(s.clone(), ctx).expect("thread");
        std::thread::sleep(5 * WATCH_PERIOD);
        assert_eq!(requests.load(Ordering::SeqCst), 0, "idle");

        s.active_keys[60].store(true, Ordering::Relaxed);
        let t0 = std::time::Instant::now();
        while requests.load(Ordering::SeqCst) == 0 && t0.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(requests.load(Ordering::SeqCst) > 0, "key press not seen");
        drop(watcher);
    }

    #[test]
    fn the_next_wake_is_the_shortest_one_needed() {
        let idle = FrameNeeds::default();
        assert_eq!(next_wake(idle), HEARTBEAT);
        let settings = FrameNeeds {
            live_readout: true,
            ..idle
        };
        assert_eq!(next_wake(settings), LIVE_READOUT);
        let busy = FrameNeeds {
            busy: true,
            ..settings
        };
        assert_eq!(next_wake(busy), BUSY);
        let shot = FrameNeeds {
            every_frame: true,
            ..busy
        };
        assert_eq!(next_wake(shot), WATCH_PERIOD);
    }
}
