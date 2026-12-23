//! The SY pitch link runs inside every SY bus pass, so it must not allocate. Own test binary
//! because of the counting `#[global_allocator]`; counting is armed per thread.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use nord_lle::sy_pitch::{install, SOURCES, TABLE, TX_BUFFERS, TX_BUFFER_PTR};
use nord_sharc::core::Core;
use nord_sharc::runner::audio_bus::{AudioBus, BusNode, Frame};

thread_local! {
    static ARMED: Cell<bool> = const { Cell::new(false) };
    static COUNT: Cell<u64> = const { Cell::new(0) };
}

struct Counting;

// SAFETY: every call goes to the system allocator unchanged; the counter only adds.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if ARMED.try_with(Cell::get).unwrap_or(false) {
            let _ = COUNT.try_with(|c| c.set(c.get() + 1));
        }
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn allocations(f: impl FnOnce()) -> u64 {
    COUNT.with(|c| c.set(0));
    ARMED.with(|a| a.set(true));
    f();
    ARMED.with(|a| a.set(false));
    COUNT.with(Cell::get)
}

/// A node that is only its core memory.
struct Mem(Core);

impl BusNode for Mem {
    fn in_frames(&self) -> usize {
        0
    }
    fn core_mut(&mut self) -> Option<&mut Core> {
        Some(&mut self.0)
    }
    fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
        Ok(Vec::new())
    }
}

/// A descriptor head and the `(index, modifier, count)` of its two descriptors.
type Ring = (u32, [(u32, u32, u32); 2]);

/// The SY's two port 3 descriptor rings as `sy_pitch::check_rx` reads them: the head, then
/// `(index, modifier, count)` of its two descriptors.
const RINGS: [Ring; 2] = [
    (0x9_35C5, [(0x9_355A, 1, 32), (0x9_3582, 0, 8)]),
    (0x9_35CD, [(TABLE, 1, 16), (0x9_3583, 0, 24)]),
];

const NAMES: [&str; 4] = ["pno2", "org1", "org2", "sy"];

/// A warmed-up bus whose voice cores hold a pitch buffer, linked to the SY when `linked`.
fn bus(linked: bool) -> AudioBus {
    let nodes = NAMES
        .iter()
        .map(|&name| {
            let mut core = Core::new(&vec![0u8; 0x24_0000]);
            if name == "sy" {
                for (head, ring) in RINGS {
                    for (i, (index, modifier, count)) in (0u32..).zip(ring) {
                        let at = head + 4 * i;
                        let next = head + 4 * ((i + 1) % 2);
                        for (k, v) in (0u32..).zip([index, modifier, count, next]) {
                            core.dm_write(at - k, v).unwrap();
                        }
                    }
                }
            } else {
                core.dm_write(TX_BUFFER_PTR, TX_BUFFERS[0]).unwrap();
                core.dm_write(TX_BUFFERS[0], 0x62C).unwrap();
            }
            Box::new(Mem(core)) as Box<dyn BusNode>
        })
        .collect();
    let mut bus = AudioBus::new(nodes, vec![]).unwrap();
    if linked {
        let names = NAMES.map(String::from);
        assert!(install(&mut bus, &names));
    }
    bus.run(4).unwrap();
    bus
}

#[test]
fn the_counter_sees_an_allocation() {
    assert!(allocations(|| drop(std::hint::black_box(vec![0u32; 16]))) > 0);
}

#[test]
fn the_link_adds_no_allocation_to_a_bus_pass() {
    let (mut plain, mut linked) = (bus(false), bus(true));
    let without = allocations(|| plain.run(64).unwrap());
    let with = allocations(|| linked.run(64).unwrap());
    assert_eq!(with, without);
    // and it did run: every voice core's first word is in its slot of the table
    let sy = linked.nodes_mut()[3].core_mut().unwrap();
    for (_, first, _) in SOURCES {
        assert_eq!(sy.dm_read(TABLE + first), Ok(0x62C));
    }
}
