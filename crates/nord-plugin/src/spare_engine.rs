//! A second engine built off the audio thread, so `reset()` never allocates (D442).
//!
//! nih-plug may call `reset()` on the audio thread. Building a `Stage4Engine` there took 18 to
//! 29 ms and 194 allocations (13.8 MB). One boxed spare circulates instead: `reset()` swaps it
//! with the live engine and sends the used one to the builder thread, which drops it and builds
//! the next spare.

use crossbeam_channel::{bounded, Receiver, Sender};
use nord_core::engine::Stage4Engine;
use std::thread::JoinHandle;

/// Stack of the builder thread: an engine is moved by value while it is built.
/// ASSUMED: 8 MiB, the usual main-thread stack; the struct is about 122 KB and a 2 MiB debug test
/// thread has overflowed on copies of it before (bean `ns4-c882`).
const BUILDER_STACK: usize = 8 << 20;

/// The spare engine and the thread that rebuilds it.
pub struct SpareEngine {
    /// Ready and never used.
    spare: Option<Box<Stage4Engine>>,
    used_tx: Option<Sender<Box<Stage4Engine>>>,
    fresh_rx: Receiver<Box<Stage4Engine>>,
    builder: Option<JoinHandle<()>>,
}

impl SpareEngine {
    /// Builds the first spare on the calling thread and starts the builder. Allocates: call it
    /// from `initialize`. `None` when the thread cannot be started.
    pub fn start(build: impl Fn() -> Stage4Engine + Send + 'static) -> Option<Self> {
        let first = Box::new(build());
        let (used_tx, used_rx) = bounded::<Box<Stage4Engine>>(1);
        let (fresh_tx, fresh_rx) = bounded(1);
        let builder = std::thread::Builder::new()
            .name("ns4-engine-builder".into())
            .stack_size(BUILDER_STACK)
            .spawn(move || {
                for mut engine in used_rx {
                    *engine = build();
                    if fresh_tx.send(engine).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            spare: Some(first),
            used_tx: Some(used_tx),
            fresh_rx,
            builder: Some(builder),
        })
    }

    /// Swaps a fresh engine into `engine`. Returns `false`, leaving `engine` alone, while the
    /// builder has not finished the next one. No allocation or free, and no wait on the builder.
    /// Waking the builder takes crossbeam's waker mutex, held only for a few instructions.
    pub fn swap_into(&mut self, engine: &mut Stage4Engine) -> bool {
        if self.spare.is_none() {
            self.spare = self.fresh_rx.try_recv().ok();
        }
        let Some(mut boxed) = self.spare.take() else {
            return false;
        };
        std::mem::swap(engine, &mut *boxed);
        if let Some(tx) = &self.used_tx {
            // One box circulates through two one-slot queues, so this cannot be full. If the
            // builder is gone, leak rather than free here.
            if let Err(err) = tx.try_send(boxed) {
                std::mem::forget(err.into_inner());
            }
        }
        true
    }
}

impl Drop for SpareEngine {
    /// Ends the builder and waits for it: the host may unload the library right after.
    fn drop(&mut self) {
        self.used_tx = None;
        if let Some(builder) = self.builder.take() {
            let _ = builder.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn a_swap_hands_out_a_fresh_engine_and_the_builder_makes_the_next_one() {
        let mut spare = SpareEngine::start(|| Stage4Engine::new(48_000.0)).unwrap();
        let mut live = Stage4Engine::new(44_100.0);
        assert!(spare.swap_into(&mut live));
        assert_eq!(live.sample_rate, 48_000.0);
        let started = Instant::now();
        live.scene.scene_2_active = true;
        while !spare.swap_into(&mut live) {
            assert!(started.elapsed() < Duration::from_secs(60), "no new spare");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(!live.scene.scene_2_active, "the second spare is fresh too");
    }
}
