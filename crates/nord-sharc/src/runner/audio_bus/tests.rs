use super::*;

/// Source that emits `frames` frames of a counter (left = n, right = -n) per pass.
pub struct Counter {
    pub n: f32,
    pub frames: usize,
    pub every: u32,
}

impl BusNode for Counter {
    fn in_frames(&self) -> usize {
        0
    }
    fn every(&self) -> u32 {
        self.every
    }
    fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
        Ok((0..self.frames)
            .map(|_| {
                self.n += 1.0;
                [self.n, -self.n]
            })
            .collect())
    }
}

/// Consumer that doubles its input.
pub struct Doubler {
    pub frames: usize,
    pub every: u32,
}

impl BusNode for Doubler {
    fn in_frames(&self) -> usize {
        self.frames
    }
    fn every(&self) -> u32 {
        self.every
    }
    fn run_pass(&mut self, input: &[Frame]) -> Result<Vec<Frame>, String> {
        Ok(input.iter().map(|f| [2.0 * f[0], 2.0 * f[1]]).collect())
    }
}

/// Adds the first auxiliary port to its main input, proving the FIFOs remain separate.
pub struct PortAdder {
    pub port: u32,
}

impl BusNode for PortAdder {
    fn in_frames(&self) -> usize {
        1
    }
    fn run_pass(&mut self, input: &[Frame]) -> Result<Vec<Frame>, String> {
        Ok(input.to_vec())
    }
    fn run_pass_with_ports(
        &mut self,
        input: &[Frame],
        ports: &[(u32, &[Frame])],
    ) -> Result<Vec<Frame>, String> {
        let aux = ports
            .iter()
            .find(|(port, _)| *port == self.port)
            .map_or([0.0; 2], |(_, frames)| frames[0]);
        Ok(vec![[input[0][0] + aux[0], input[0][1] + aux[1]]])
    }
}

fn counter(frames: usize, every: u32) -> Box<dyn BusNode> {
    Box::new(Counter {
        n: 0.0,
        frames,
        every,
    })
}

fn route(from: usize, to: Dest, gain: f32) -> Route {
    Route { from, to, gain }
}

#[test]
fn a_hop_costs_one_tick_and_the_first_pass_underruns() {
    let nodes: Vec<Box<dyn BusNode>> = vec![
        counter(2, 1),
        Box::new(Doubler {
            frames: 2,
            every: 1,
        }),
    ];
    let routes = vec![route(0, Dest::Node(1), 1.0), route(1, Dest::Host, 1.0)];
    let mut bus = AudioBus::new(nodes, routes).unwrap();
    bus.run(3).unwrap();
    // tick 0: Doubler sees zeros (underrun of 2 frames); ticks 1, 2 see the counter frames
    assert_eq!(bus.underruns, vec![0, 2]);
    assert_eq!(bus.host.left, vec![0.0, 0.0, 2.0, 4.0, 6.0, 8.0]);
    assert_eq!(bus.host.right, vec![0.0, 0.0, -2.0, -4.0, -6.0, -8.0]);
}

#[test]
fn routes_add_with_their_gains_and_a_slow_consumer_drains_its_fifo() {
    let nodes: Vec<Box<dyn BusNode>> = vec![
        counter(2, 1),
        counter(2, 1),
        Box::new(Doubler {
            frames: 4,
            every: 2,
        }),
    ];
    let routes = vec![
        route(0, Dest::Node(2), 1.0),
        route(1, Dest::Node(2), 0.5),
        route(2, Dest::Host, 1.0),
    ];
    let mut bus = AudioBus::new(nodes, routes).unwrap();
    bus.push_input(2, &[[1.0, 1.0]; 4]); // start-up fill: no underrun on tick 0
    bus.run(4).unwrap();
    assert_eq!(bus.underruns[2], 0);
    // tick 0: input = fill (x2 = 2.0); tick 2 input = 4 frames of (a + 0.5 b) from ticks 0, 1:
    // tick 0 frames 1,2 (a) + 0.5 * (1,2) (b) = 1.5, 3.0; tick 1 frames 3,4 -> 4.5, 6.0
    assert_eq!(bus.host.left, vec![2.0, 2.0, 2.0, 2.0, 3.0, 6.0, 9.0, 12.0]);
    assert_eq!(
        bus.queued(2),
        4,
        "ticks 2 and 3 refilled it for the pass of tick 4"
    );
}

#[test]
fn an_auxiliary_port_keeps_its_frames_separate_from_the_main_input() {
    let nodes: Vec<Box<dyn BusNode>> = vec![counter(1, 1), Box::new(PortAdder { port: 9 })];
    let routes = vec![
        route(0, Dest::Node(1), 1.0),
        route(0, Dest::NodePort { node: 1, port: 9 }, 0.5),
        route(1, Dest::Host, 1.0),
    ];
    let mut bus = AudioBus::new(nodes, routes).unwrap();
    bus.run(2).unwrap();
    assert_eq!(bus.host.left, vec![0.0, 1.5]);
    assert_eq!(bus.host.right, vec![0.0, -1.5]);
}

#[test]
fn bad_routes_and_failing_nodes_are_reported() {
    let n = |k: usize| (0..k).map(|_| counter(1, 1)).collect::<Vec<_>>();
    assert!(AudioBus::new(n(1), vec![route(1, Dest::Host, 1.0)]).is_err());
    assert!(AudioBus::new(n(1), vec![route(0, Dest::Node(3), 1.0)]).is_err());
    struct Bad;
    impl BusNode for Bad {
        fn in_frames(&self) -> usize {
            0
        }
        fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
            Err("stuck".into())
        }
    }
    let mut bus = AudioBus::new(vec![Box::new(Bad)], vec![]).unwrap();
    let e = bus.run_tick().unwrap_err();
    assert!(e.contains("tick 0 node 0: stuck"), "{e}");
}

#[test]
fn nodes_without_a_message_path_refuse_posts_and_the_bus_times_the_nodes() {
    let mut bus = AudioBus::new(vec![counter(1, 1)], vec![]).unwrap();
    assert!(!bus.post(0, 1, 2), "a test double takes no ARM message");
    assert!(!bus.post(7, 1, 2), "no such node");
    bus.run(3).unwrap();
    assert_eq!(bus.node_ns.len(), 1);
    let l = bus.node_levels[0];
    assert!(
        l.output.peak > 0.0 && l.output.rms() > 0.0,
        "the counter source is not silent"
    );
    assert_eq!((l.output.first_nonzero_tick, l.input.samples), (Some(0), 0));
    let mut z = Level::default();
    z.add(&[[0.0, f32::NAN], [f32::INFINITY, 0.0]], 4);
    assert_eq!((z.peak, z.samples, z.first_nonzero_tick), (0.0, 2, None));
    assert_eq!(
        z.non_finite, 2,
        "NaN and inf are counted, not read as silence"
    );
}

struct MultiPortSource {
    main: Vec<Frame>,
    aux: Vec<Frame>,
}

impl BusNode for MultiPortSource {
    fn in_frames(&self) -> usize {
        0
    }
    fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
        Ok(self.main.clone())
    }
    fn port_output(&self, port: u32) -> &[Frame] {
        if port == 7 {
            &self.aux
        } else {
            &[]
        }
    }
}

#[test]
fn port_routes_deliver_auxiliary_source_ports_and_validate_indices() {
    let src = MultiPortSource {
        main: vec![[0.1, 0.2]],
        aux: vec![[0.5, -0.5]],
    };
    let mut bus = AudioBus::new(
        vec![Box::new(src), Box::new(PortAdder { port: 2 })],
        vec![route(1, Dest::Host, 1.0)],
    )
    .unwrap();
    assert!(bus
        .add_port_route(PortRoute {
            from: 9,
            from_port: 7,
            to: Dest::Host,
            gain: 1.0,
        })
        .is_err());
    assert!(bus
        .add_port_route(PortRoute {
            from: 0,
            from_port: 7,
            to: Dest::Node(9),
            gain: 1.0,
        })
        .is_err());
    bus.add_port_route(PortRoute {
        from: 0,
        from_port: 7,
        to: Dest::NodePort { node: 1, port: 2 },
        gain: 0.5,
    })
    .unwrap();
    bus.run(2).unwrap();
    assert_eq!(bus.host.left, vec![0.0, 0.25]);
    assert_eq!(bus.host.right, vec![0.0, -0.25]);
}

#[test]
fn the_link_runs_before_the_observer_and_outlives_it() {
    use std::sync::{Arc, Mutex};
    struct Note(Arc<Mutex<Vec<&'static str>>>, &'static str);
    impl super::PassHook for Note {
        fn before(&mut self, _: usize, _: &mut [Box<dyn BusNode>]) {
            self.0.lock().unwrap().push(self.1);
        }
    }
    struct Still;
    impl BusNode for Still {
        fn in_frames(&self) -> usize {
            0
        }
        fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
            Ok(vec![])
        }
    }
    let seen = Arc::new(Mutex::new(Vec::new()));
    let mut b = AudioBus::new(vec![Box::new(Still)], vec![]).unwrap();
    b.set_pass_hook(Some(Box::new(Note(seen.clone(), "observer"))));
    b.set_link_hook(Some(Box::new(Note(seen.clone(), "link"))));
    b.run(1).unwrap();
    b.set_pass_hook(None);
    b.run(1).unwrap();
    assert_eq!(*seen.lock().unwrap(), ["link", "observer", "link"]);
    // a node with no core takes no link write
    assert!(!Still.write_dm(0, &[1]));
}
