//! Taps on a bus node: [`Tap`] digests what a node outputs and records the ARM messages posted to
//! it; [`Replay`] feeds a recorded message stream back into a node from inside its own pass.
//!
//! Both are plain `BusNode` wrappers, so they work on `AudioBus`, `ThreadedBus` and inside
//! `LleEngine` alike and never change a sample: they forward `in_frames`, `every`, `core_mut`,
//! `run_pass` and `post` unchanged. The shared capture sits behind a `Mutex`: this is an offline
//! evidence harness, not the audio path, and the lock is taken once per pass.
//!
//! A message is recorded with the index of the node's next pass (the pass that will see it, as
//! `CoreNode::post` stamps it). [`Replay`] posts it right before that pass, which delivers it at
//! the same point whichever bus runs the node and however its threads interleave: the replay
//! needs no cross-thread coordination.

use super::digest::StreamDigest;
use nord_sharc::core::Core;
use nord_sharc::runner::audio_bus::{BusNode, Frame};
use std::sync::{Arc, Mutex, MutexGuard};

/// One ARM message a node accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Post {
    /// The node's own pass count when it arrived: it is delivered before this pass.
    pub pass: u64,
    pub word1: u32,
    pub word2: u32,
}

/// What a [`Tap`] saw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Capture {
    /// Digest of the frames the node produced.
    pub out: StreamDigest,
    /// Passes the node ran.
    pub passes: u64,
    /// Messages the node accepted, in arrival order.
    pub posts: Vec<Post>,
    /// The frames the node produced; kept only after [`Shared::record`] (audio for WAV files).
    pub frames: Vec<Frame>,
    record: bool,
}

/// A capture shared between a [`Tap`] and the harness that reads it.
#[derive(Clone, Debug, Default)]
pub struct Shared(Arc<Mutex<Capture>>);

impl Shared {
    /// A poisoned lock (a node panicked) still holds the data it had.
    pub fn lock(&self) -> MutexGuard<'_, Capture> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Keeps the output frames from now on (off by default: digests need none).
    pub fn record(&self) {
        self.lock().record = true;
    }

    /// A copy of the capture so far.
    pub fn snapshot(&self) -> Capture {
        self.lock().clone()
    }
}

/// Digests and records one node. `N` is `dyn BusNode` or `dyn BusNode + Send`.
pub struct Tap<N: BusNode + ?Sized> {
    inner: Box<N>,
    cap: Shared,
}

impl<N: BusNode + ?Sized> Tap<N> {
    /// Wraps `inner`; read the result through the returned [`Shared`].
    pub fn new(inner: Box<N>) -> (Self, Shared) {
        let cap = Shared::default();
        (
            Self {
                inner,
                cap: cap.clone(),
            },
            cap,
        )
    }
}

impl<N: BusNode + ?Sized> BusNode for Tap<N> {
    fn in_frames(&self) -> usize {
        self.inner.in_frames()
    }

    fn every(&self) -> u32 {
        self.inner.every()
    }

    fn core_mut(&mut self) -> Option<&mut Core> {
        self.inner.core_mut()
    }

    fn run_pass(&mut self, input: &[Frame]) -> Result<Vec<Frame>, String> {
        let out = self.inner.run_pass(input)?;
        let mut c = self.cap.lock();
        c.out.add(&out);
        if c.record {
            c.frames.extend_from_slice(&out);
        }
        c.passes += 1;
        Ok(out)
    }

    fn post(&mut self, word1: u32, word2: u32) -> bool {
        let taken = self.inner.post(word1, word2);
        if taken {
            let mut c = self.cap.lock();
            let pass = c.passes;
            c.posts.push(Post { pass, word1, word2 });
        }
        taken
    }
}

/// Posts a recorded message stream to a node before the passes that saw them.
pub struct Replay<N: BusNode + ?Sized> {
    inner: Box<N>,
    posts: Vec<Post>,
    next: usize,
    pass: u64,
}

impl<N: BusNode + ?Sized> Replay<N> {
    /// `posts` in arrival order (as [`Capture::posts`]).
    pub fn new(inner: Box<N>, posts: Vec<Post>) -> Self {
        Self {
            inner,
            posts,
            next: 0,
            pass: 0,
        }
    }
}

impl<N: BusNode + ?Sized> BusNode for Replay<N> {
    fn in_frames(&self) -> usize {
        self.inner.in_frames()
    }

    fn every(&self) -> u32 {
        self.inner.every()
    }

    fn core_mut(&mut self) -> Option<&mut Core> {
        self.inner.core_mut()
    }

    fn run_pass(&mut self, input: &[Frame]) -> Result<Vec<Frame>, String> {
        while let Some(p) = self.posts.get(self.next).filter(|p| p.pass <= self.pass) {
            self.inner.post(p.word1, p.word2);
            self.next += 1;
        }
        self.pass += 1;
        self.inner.run_pass(input)
    }

    fn post(&mut self, word1: u32, word2: u32) -> bool {
        self.inner.post(word1, word2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_sharc::runner::audio_bus::{AudioBus, Dest, Route};

    /// A source whose output is the sum of the words posted so far.
    struct Acc(u32);
    impl BusNode for Acc {
        fn in_frames(&self) -> usize {
            0
        }
        fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
            Ok(vec![[self.0 as f32; 2]])
        }
        fn post(&mut self, w1: u32, w2: u32) -> bool {
            self.0 += w1 + w2;
            true
        }
    }

    fn bus(node: Box<dyn BusNode>) -> AudioBus {
        let r = Route {
            from: 0,
            to: Dest::Host,
            gain: 1.0,
        };
        AudioBus::new(vec![node], vec![r]).unwrap()
    }

    #[test]
    fn a_tap_changes_nothing_and_records_output_passes_and_posts() {
        let (tap, cap) = Tap::<dyn BusNode>::new(Box::new(Acc(0)));
        let mut b = bus(Box::new(tap));
        b.run(2).unwrap();
        assert!(b.post(0, 1, 2));
        b.run(2).unwrap();
        assert_eq!(b.host.left, vec![0.0, 0.0, 3.0, 3.0]);
        let c = cap.snapshot();
        assert_eq!((c.passes, c.out.frames), (4, 4));
        assert_eq!(
            c.posts,
            vec![Post {
                pass: 2,
                word1: 1,
                word2: 2
            }]
        );
        assert_eq!(c.out, StreamDigest::of_stereo(&b.host.left, &b.host.right));
    }

    #[test]
    fn a_node_that_refuses_posts_records_none() {
        struct Deaf;
        impl BusNode for Deaf {
            fn in_frames(&self) -> usize {
                0
            }
            fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
                Ok(vec![])
            }
        }
        let (mut t, cap) = Tap::<dyn BusNode>::new(Box::new(Deaf));
        assert!(!t.post(1, 2));
        assert!(cap.lock().posts.is_empty());
    }

    #[test]
    fn replaying_the_recorded_posts_reproduces_the_run() {
        let (tap, cap) = Tap::<dyn BusNode>::new(Box::new(Acc(0)));
        let mut live = bus(Box::new(tap));
        live.run(1).unwrap();
        live.post(0, 4, 0);
        live.run(2).unwrap();
        live.post(0, 0, 8);
        live.post(0, 1, 0);
        live.run(2).unwrap();
        let posts = cap.snapshot().posts;
        assert_eq!(posts.iter().map(|p| p.pass).collect::<Vec<_>>(), [1, 3, 3]);
        let mut again = bus(Box::new(Replay::new(Box::new(Acc(0)), posts)));
        again.run(5).unwrap();
        assert_eq!(again.host, live.host);
    }
}
