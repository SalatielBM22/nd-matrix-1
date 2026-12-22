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
//!
//! The engine also writes into the SMP core outside the message stream: the page refill places the
//! bound `.npno` when a stroke descriptor appears (`LleEngine::bind_smp`). [`Replay::with_flash`]
//! runs the same watcher over the replayed posts, so the same placements happen at the same posts.

use super::digest::StreamDigest;
use crate::smp_refill::{bind_flash, SmpRefill};
use nord_sharc::core::Core;
use nord_sharc::runner::audio_bus::{BusNode, Frame};
use nord_sharc::runner::live_flash;
use std::sync::{Arc, Mutex, MutexGuard};

/// One ARM message a node accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Post {
    /// The node's own pass count when it arrived: it is delivered before this pass.
    pub pass: u64,
    pub word1: u32,
    pub word2: u32,
}

/// Words the engine's chip to chip link wrote into the node ([`BusNode::write_dm`]): they are
/// written again before every pass from `pass` on, until another write to `at` replaces them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkWrite {
    pub pass: u64,
    pub at: u32,
    pub words: Vec<u32>,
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
    /// Link writes, only where the words changed.
    pub links: Vec<LinkWrite>,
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
        self.run_pass_with_ports(input, &[])
    }

    fn run_pass_with_ports(
        &mut self,
        input: &[Frame],
        ports: &[(u32, &[Frame])],
    ) -> Result<Vec<Frame>, String> {
        let out = self.inner.run_pass_with_ports(input, ports)?;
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

    fn write_dm(&mut self, at: u32, words: &[u32]) -> bool {
        let taken = self.inner.write_dm(at, words);
        if taken {
            let mut c = self.cap.lock();
            let held = c.links.iter().rev().find(|l| l.at == at);
            if held.is_none_or(|l| l.words != words) {
                let pass = c.passes;
                c.links.push(LinkWrite {
                    pass,
                    at,
                    words: words.to_vec(),
                });
            }
        }
        taken
    }

    fn port_output(&self, port: u32) -> &[Frame] {
        self.inner.port_output(port)
    }

    fn set_layer_ports(&mut self, on: bool) -> bool {
        self.inner.set_layer_ports(on)
    }

    fn set_voice_tap(&mut self, on: bool) -> bool {
        self.inner.set_voice_tap(on)
    }
}

/// Posts a recorded message stream to a node before the passes that saw them.
pub struct Replay<N: BusNode + ?Sized> {
    inner: Box<N>,
    posts: Vec<Post>,
    next: usize,
    pass: u64,
    links: std::collections::VecDeque<LinkWrite>,
    /// The words of each link written so far, by address.
    held: std::collections::BTreeMap<u32, Vec<u32>>,
    /// The SMP page refill: the watcher of the bound `.npno`, run on every replayed post.
    refill: Option<SmpRefill>,
}

impl<N: BusNode + ?Sized> Replay<N> {
    /// `posts` in arrival order (as [`Capture::posts`]).
    pub fn new(inner: Box<N>, posts: Vec<Post>) -> Self {
        Self {
            inner,
            posts,
            next: 0,
            pass: 0,
            links: Default::default(),
            held: Default::default(),
            refill: None,
        }
    }

    /// Replays the link writes of the run (as [`Capture::links`]).
    pub fn with_links(mut self, links: Vec<LinkWrite>) -> Self {
        self.links = links.into();
        self
    }

    /// Serves `npno` as the flash of the node's core and places strokes as the engine does.
    pub fn with_flash(mut self, npno: Vec<u8>) -> Result<Self, String> {
        let watcher = SmpRefill::new(&npno)?;
        let core = self
            .inner
            .core_mut()
            .ok_or("the node has no core for a flash")?;
        bind_flash(core, npno);
        self.refill = Some(watcher);
        Ok(self)
    }

    /// The engine's step for one SMP message: the watcher offers a directory index, the core
    /// places it; a bad descriptor is counted by the engine and skipped here alike.
    fn refill_on(&mut self, word: u32, value: u32) {
        let Some(rec11) = self.refill.as_mut().and_then(|r| r.observe(word, value)) else {
            return;
        };
        let placed = self
            .inner
            .core_mut()
            .is_some_and(|c| live_flash::place(c, rec11).is_ok());
        if let (true, Some(r)) = (placed, self.refill.as_mut()) {
            r.confirm_placed(rec11);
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
        self.run_pass_with_ports(input, &[])
    }

    fn run_pass_with_ports(
        &mut self,
        input: &[Frame],
        ports: &[(u32, &[Frame])],
    ) -> Result<Vec<Frame>, String> {
        while let Some(p) = self.posts.get(self.next).filter(|p| p.pass <= self.pass) {
            let (w1, w2) = (p.word1, p.word2);
            self.inner.post(w1, w2);
            self.refill_on(w1, w2);
            self.next += 1;
        }
        while let Some(l) = self.links.front().filter(|l| l.pass <= self.pass) {
            self.held.insert(l.at, l.words.clone());
            self.links.pop_front();
        }
        for (&at, words) in &self.held {
            self.inner.write_dm(at, words);
        }
        self.pass += 1;
        self.inner.run_pass_with_ports(input, ports)
    }

    fn post(&mut self, word1: u32, word2: u32) -> bool {
        self.inner.post(word1, word2)
    }

    fn write_dm(&mut self, at: u32, words: &[u32]) -> bool {
        self.inner.write_dm(at, words)
    }

    fn port_output(&self, port: u32) -> &[Frame] {
        self.inner.port_output(port)
    }

    fn set_layer_ports(&mut self, on: bool) -> bool {
        self.inner.set_layer_ports(on)
    }

    fn set_voice_tap(&mut self, on: bool) -> bool {
        self.inner.set_voice_tap(on)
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

    /// A node that owns a core and produces nothing.
    struct Cored(Option<Core>);
    impl BusNode for Cored {
        fn in_frames(&self) -> usize {
            0
        }
        fn core_mut(&mut self) -> Option<&mut Core> {
            self.0.as_mut()
        }
        fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
            Ok(vec![])
        }
    }

    /// The engine places the bound `.npno` when a stroke descriptor appears
    /// (`engine_tests::a_bound_npno_is_placed_when_the_smp_descriptor_appears`); the replay of the
    /// same posts must place it too, at the same pass, or an SMP scenario would replay silent.
    #[test]
    fn a_replay_with_a_flash_places_the_file_at_the_descriptor() {
        use crate::smp_refill::{CHANNELS_AT, CNSP_BASE, NSTROKES_AT, STROKE_SIZE, STROKE_TABLE};
        use nord_sharc::core::periph::smpflash::SmpFlash;
        let mut npno = vec![0u8; STROKE_TABLE + STROKE_SIZE];
        npno[CHANNELS_AT..CHANNELS_AT + 2].copy_from_slice(&2u16.to_be_bytes());
        npno[NSTROKES_AT..NSTROKES_AT + 2].copy_from_slice(&1u16.to_be_bytes());
        npno[STROKE_TABLE + 8..STROKE_TABLE + 12]
            .copy_from_slice(&(2044u32 * 7 - 148 - CNSP_BASE).to_be_bytes());
        npno[STROKE_TABLE + 0x0E..STROKE_TABLE + 0x12].copy_from_slice(&4321u32.to_be_bytes());
        let base = 0x9_3000;
        let post = |pass, word1, word2| Post { pass, word1, word2 };
        let posts = vec![
            post(0, base, 5),
            post(0, base + 1, 7),
            post(1, base + 2, 4321),
        ];
        let node = || Box::new(Cored(Some(Core::new(&vec![0u8; 0x24_0000]))));
        let mut r = Replay::<dyn BusNode>::new(node(), posts.clone())
            .with_flash(npno.clone())
            .unwrap();
        r.run_pass(&[]).unwrap();
        assert_eq!(
            r.refill.as_ref().unwrap().placed,
            0,
            "descriptor not complete yet"
        );
        r.run_pass(&[]).unwrap();
        assert_eq!(r.refill.as_ref().unwrap().placed, 1);
        let core = r.core_mut().unwrap();
        let flash = core.epchain().unwrap().flash.as_ref().unwrap();
        assert_eq!(flash.base(), SmpFlash::base_for(5));
        // without a flash nothing is placed, and a node without a core refuses one
        let mut plain = Replay::<dyn BusNode>::new(node(), posts.clone());
        plain.run_pass(&[]).unwrap();
        plain.run_pass(&[]).unwrap();
        assert!(plain.refill.is_none());
        assert!(Replay::<dyn BusNode>::new(Box::new(Cored(None)), posts)
            .with_flash(npno)
            .is_err());
    }

    #[test]
    fn tap_and_replay_forward_layer_ports_and_run_pass_with_ports() {
        type PortLog = Arc<Mutex<Vec<(u32, Vec<Frame>)>>>;
        struct Ported {
            layer_ports: bool,
            taps: Arc<Mutex<Vec<bool>>>,
            port_out: Vec<Frame>,
            saw_ports: PortLog,
        }
        impl BusNode for Ported {
            fn in_frames(&self) -> usize {
                0
            }
            fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
                Ok(vec![[0.2, -0.2]])
            }
            fn run_pass_with_ports(
                &mut self,
                input: &[Frame],
                ports: &[(u32, &[Frame])],
            ) -> Result<Vec<Frame>, String> {
                *self.saw_ports.lock().unwrap() =
                    ports.iter().map(|(p, f)| (*p, f.to_vec())).collect();
                self.run_pass(input)
            }
            fn port_output(&self, port: u32) -> &[Frame] {
                if self.layer_ports && port == 3 {
                    &self.port_out
                } else {
                    &[]
                }
            }
            fn set_layer_ports(&mut self, on: bool) -> bool {
                self.layer_ports = on;
                true
            }
            fn set_voice_tap(&mut self, on: bool) -> bool {
                self.taps.lock().unwrap().push(on);
                true
            }
        }

        let tap_saw = Arc::new(Mutex::new(Vec::new()));
        let taps = Arc::new(Mutex::new(Vec::new()));
        let (mut tap, cap) = Tap::<dyn BusNode>::new(Box::new(Ported {
            layer_ports: false,
            taps: taps.clone(),
            port_out: vec![[0.4, -0.4]],
            saw_ports: tap_saw.clone(),
        }));
        assert!(tap.port_output(3).is_empty());
        assert!(tap.set_voice_tap(true));
        assert!(tap.set_voice_tap(false));
        assert_eq!(
            *taps.lock().unwrap(),
            vec![true, false],
            "Tap forwards the value"
        );
        taps.lock().unwrap().clear();
        assert!(tap.set_layer_ports(true));
        assert_eq!(tap.port_output(3), &[[0.4, -0.4]]);
        let extra = [[0.75, -0.75]];
        assert_eq!(
            tap.run_pass_with_ports(&[], &[(5, &extra)]).unwrap(),
            vec![[0.2, -0.2]]
        );
        assert_eq!(cap.snapshot().passes, 1);
        assert_eq!(*tap_saw.lock().unwrap(), vec![(5, vec![[0.75, -0.75]])]);

        let rep_saw = Arc::new(Mutex::new(Vec::new()));
        let mut rep = Replay::<dyn BusNode>::new(
            Box::new(Ported {
                layer_ports: false,
                taps: taps.clone(),
                port_out: vec![[0.6, -0.6]],
                saw_ports: rep_saw.clone(),
            }),
            vec![],
        );
        assert!(rep.port_output(3).is_empty());
        assert!(rep.set_voice_tap(true));
        assert!(rep.set_voice_tap(false));
        assert_eq!(
            *taps.lock().unwrap(),
            vec![true, false],
            "Replay forwards the value"
        );
        assert!(rep.set_layer_ports(true));
        assert_eq!(rep.port_output(3), &[[0.6, -0.6]]);
        assert_eq!(
            rep.run_pass_with_ports(&[], &[(6, &extra)]).unwrap(),
            vec![[0.2, -0.2]]
        );
        assert_eq!(*rep_saw.lock().unwrap(), vec![(6, vec![[0.75, -0.75]])]);
    }

    /// A node whose output is the word the link wrote, which it then clears (as a chip that
    /// consumes its table would).
    struct Table(Core);
    impl BusNode for Table {
        fn in_frames(&self) -> usize {
            0
        }
        fn core_mut(&mut self) -> Option<&mut Core> {
            Some(&mut self.0)
        }
        fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
            let v = self.0.dm_read(0x9_354A).unwrap_or(0);
            let _ = self.0.dm_write(0x9_354A, 0);
            Ok(vec![[v as f32; 2]])
        }
    }

    #[test]
    fn link_writes_are_recorded_on_change_and_replayed_before_every_pass() {
        let table = || Box::new(Table(Core::new(&vec![0u8; 0x24_0000])));
        let (mut tap, cap) = Tap::<dyn BusNode>::new(table());
        let mut want = Vec::new();
        for word in [None, Some(5), Some(5), Some(9)] {
            if let Some(w) = word {
                assert!(tap.write_dm(0x9_354A, &[w]));
            }
            want.extend(tap.run_pass(&[]).unwrap());
        }
        let links = cap.snapshot().links;
        assert_eq!(links.iter().map(|l| l.pass).collect::<Vec<_>>(), [1, 3]);
        let mut replay = Replay::<dyn BusNode>::new(table(), vec![]).with_links(links);
        let got: Vec<Frame> = (0..4).flat_map(|_| replay.run_pass(&[]).unwrap()).collect();
        assert_eq!(got, want);
        assert_eq!(want, [[0.0; 2], [5.0; 2], [5.0; 2], [9.0; 2]]);
    }
}
