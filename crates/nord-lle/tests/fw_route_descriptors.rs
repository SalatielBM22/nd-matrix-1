//! Prints the SPORT DMA descriptors behind `--fx-routing firmware` (D482) from the real images and
//! checks every claim of `docs/research/lle-fx-routing.md` section 1 against them.
//!
//! Needs local, never committed images (D20, D128); without them it prints `SKIPPED` and passes:
//!
//! ```text
//! NS4_LLE_DIR=DIR cargo test -p nord-lle --test fw_route_descriptors -- --nocapture
//!   DIR/{PNO,ORG,FX}/core1_l2.bin   `tools/ns4_dsp_ldr.py IMAGE --sram OUT`
//! ```

use nord_lle::fw_route::desc::{parse, Desc};
use nord_lle::fw_route::read_plan;
use std::path::PathBuf;

/// FX core 2's output block in FX core 1's memory (`fx_run::FX2`).
const FX2_OUT: std::ops::Range<u32> = 0xB_00C8..0xB_00D0;

#[test]
fn the_descriptors_of_the_images_say_what_the_research_note_says() {
    let Some(dir) = std::env::var_os("NS4_LLE_DIR").map(PathBuf::from) else {
        println!("SKIPPED: set NS4_LLE_DIR");
        return;
    };
    let read = |chip: &str| -> Option<Vec<Desc>> {
        let l2 = std::fs::read(dir.join(chip).join("core1_l2.bin")).ok()?;
        Some(parse(&l2))
    };
    let (Some(pno), Some(org), Some(fx)) = (read("PNO"), read("ORG"), read("FX")) else {
        println!("SKIPPED: {} lacks a core1_l2.bin", dir.display());
        return;
    };
    for (name, table) in [("PNO", &pno), ("ORG", &org), ("FX", &fx)] {
        for d in table {
            let words = d.words();
            let Some(&(core, at)) = words.first() else {
                continue;
            };
            println!(
                "{name} {} core {} DM({at:#07x}) x={} y={} words={}{}",
                if d.is_receive() { "RX" } else { "TX" },
                core + 1,
                d.xcnt,
                d.ycnt,
                words.len(),
                if d.is_2d() { " 2D" } else { "" },
            );
        }
    }

    // `read_plan` checks the three transmitters, the X/Y shape, the split and the block spacing
    let plan = read_plan(&dir).unwrap();
    // the SY rings: one 80 word unit per synth core, at the pass input words of the voice code
    for r in &plan.sy {
        println!(
            "sy -> {} slices {} and {} at {:#x?}",
            r.dest,
            2 * r.pair,
            2 * r.pair + 1,
            r.halves
        );
        assert_eq!(r.halves, [0xB_0078, 0xC_0078]);
    }
    assert_eq!(plan.sy.len(), 3);
    assert_eq!(
        plan.smp.0,
        [[0xC_0234, 0xC_023E], [0xB_00B4, 0xB_00BE]],
        "the SMP receive slots of both FX cores"
    );
    let links = plan.links;
    for l in &links {
        let [a, b] = &l.rx;
        println!(
            "plan {} -> block {} at {:#x} / {:#x}",
            l.source, l.block, a.base, b.base
        );
        assert_eq!(
            [a.base, b.base],
            [0xC_01BC, 0xB_003C].map(|s| s + 0x28 * l.block as u32)
        );
        // odd wire words go to FX core 2 at the DM offset of the even ones
        for pair in a.words.chunks(2) {
            assert_eq!((pair[0].0, pair[1].0, pair[0].1), (0, 1, pair[1].1));
        }
    }
    let tx: Vec<&Desc> = fx.iter().filter(|d| !d.is_receive()).collect();
    for dac in [0xC_0430, 0xC_0440] {
        assert!(tx.iter().any(|d| d.words().first() == Some(&(0, dac))));
    }
    assert!(
        tx.iter()
            .flat_map(|d| d.words())
            .all(|(c, w)| c != 0 || !FX2_OUT.contains(&w)),
        "an FX transmit descriptor uses FX core 2's output block"
    );
}
