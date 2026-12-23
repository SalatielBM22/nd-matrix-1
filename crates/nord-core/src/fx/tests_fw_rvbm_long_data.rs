//! Long-window golden fingerprints of the multi-tap reverb: oracle output of `0x120FDB` over
//! 30,000 calls (2.76 s at the DSP frame rate), longer than every tail of the ten types.
//!
//! Derived numbers of `python tools/fx_rvbmulti.py golden <core2_sram.bin> --calls 30000`, committed
//! as `docs/research/data/fx-rvbmulti-golden-long.csv`; same columns as `tests_fw_rvbm_golden_data.rs`.

use super::tests_fw_rvbm_golden_data::Golden;

pub(super) const GOLDEN_LONG: [Golden; 20] = [
    Golden {
        rvb_type: 2,
        noise: false,
        amount: 127,
        calls: 30000,
        hash: 0x0fc218b0b630f84f,
        nonzero: 61711,
        first: 848,
    },
    Golden {
        rvb_type: 2,
        noise: true,
        amount: 63,
        calls: 30000,
        hash: 0x07ea0b8fd3d87fb1,
        nonzero: 240000,
        first: 0,
    },
    Golden {
        rvb_type: 3,
        noise: false,
        amount: 127,
        calls: 30000,
        hash: 0x30812dc64227cecd,
        nonzero: 61606,
        first: 1912,
    },
    Golden {
        rvb_type: 3,
        noise: true,
        amount: 63,
        calls: 30000,
        hash: 0xc68dab6f0bfb9889,
        nonzero: 240000,
        first: 0,
    },
    Golden {
        rvb_type: 4,
        noise: false,
        amount: 127,
        calls: 30000,
        hash: 0x04d8544957d33bf8,
        nonzero: 80480,
        first: 1061,
    },
    Golden {
        rvb_type: 4,
        noise: true,
        amount: 63,
        calls: 30000,
        hash: 0x64182151fe2da5ce,
        nonzero: 240000,
        first: 0,
    },
    Golden {
        rvb_type: 5,
        noise: false,
        amount: 127,
        calls: 30000,
        hash: 0x6fba994995676b61,
        nonzero: 78982,
        first: 2557,
    },
    Golden {
        rvb_type: 5,
        noise: true,
        amount: 63,
        calls: 30000,
        hash: 0xd67f249ec005287d,
        nonzero: 240000,
        first: 0,
    },
    Golden {
        rvb_type: 6,
        noise: false,
        amount: 127,
        calls: 30000,
        hash: 0xa6d1d14cb33d49aa,
        nonzero: 104250,
        first: 1219,
    },
    Golden {
        rvb_type: 6,
        noise: true,
        amount: 63,
        calls: 30000,
        hash: 0xc1ad02bda3e5ecff,
        nonzero: 240000,
        first: 0,
    },
    Golden {
        rvb_type: 7,
        noise: false,
        amount: 127,
        calls: 30000,
        hash: 0x737b5898f35635a5,
        nonzero: 103208,
        first: 1219,
    },
    Golden {
        rvb_type: 7,
        noise: true,
        amount: 63,
        calls: 30000,
        hash: 0x0667ffa6fb793c9d,
        nonzero: 240000,
        first: 0,
    },
    Golden {
        rvb_type: 8,
        noise: false,
        amount: 127,
        calls: 30000,
        hash: 0x88a5a3a40d16783e,
        nonzero: 137562,
        first: 2157,
    },
    Golden {
        rvb_type: 8,
        noise: true,
        amount: 63,
        calls: 30000,
        hash: 0x434459279fa873e8,
        nonzero: 240000,
        first: 0,
    },
    Golden {
        rvb_type: 9,
        noise: false,
        amount: 127,
        calls: 30000,
        hash: 0xe354f3493c6d6e2d,
        nonzero: 137921,
        first: 2157,
    },
    Golden {
        rvb_type: 9,
        noise: true,
        amount: 63,
        calls: 30000,
        hash: 0xddc544801d5792fb,
        nonzero: 240000,
        first: 0,
    },
    Golden {
        rvb_type: 10,
        noise: false,
        amount: 127,
        calls: 30000,
        hash: 0xad50276f7158147a,
        nonzero: 139599,
        first: 3025,
    },
    Golden {
        rvb_type: 10,
        noise: true,
        amount: 63,
        calls: 30000,
        hash: 0x3fbe744d969e28a2,
        nonzero: 240000,
        first: 0,
    },
    Golden {
        rvb_type: 11,
        noise: false,
        amount: 127,
        calls: 30000,
        hash: 0x3dd438e0b94ca887,
        nonzero: 138668,
        first: 3025,
    },
    Golden {
        rvb_type: 11,
        noise: true,
        amount: 63,
        calls: 30000,
        hash: 0x468e2905b88479de,
        nonzero: 240000,
        first: 0,
    },
];

#[test]
fn the_long_table_covers_the_ten_types_with_both_signals() {
    assert_eq!(GOLDEN_LONG.len(), 20);
    for t in [2, 3, 4, 5, 6, 7, 8, 9, 10, 11] {
        assert_eq!(GOLDEN_LONG.iter().filter(|g| g.rvb_type == t).count(), 2);
    }
    assert!(GOLDEN_LONG.iter().all(|g| g.calls == 30_000));
}

/// The table equals the committed CSV (`docs/research/data/fx-rvbmulti-golden-long.csv`). The CSV
/// itself needs the local FX image and the oracle to regenerate, so CI cannot check it against
/// the oracle.
#[test]
fn the_table_equals_the_committed_csv() {
    let csv = include_str!("../../../../docs/research/data/fx-rvbmulti-golden-long.csv");
    let rows: Vec<Vec<&str>> = csv
        .lines()
        .skip(1)
        .map(|l| l.trim().split(',').collect())
        .collect();
    assert_eq!(rows.len(), GOLDEN_LONG.len());
    for (r, g) in rows.iter().zip(&GOLDEN_LONG) {
        assert_eq!(r[0].parse::<usize>().unwrap(), g.rvb_type);
        assert_eq!(r[1] == "noise", g.noise);
        assert_eq!(r[2].parse::<usize>().unwrap(), g.amount);
        assert_eq!(r[3].parse::<usize>().unwrap(), g.calls);
        assert_eq!(u64::from_str_radix(&r[4][2..], 16).unwrap(), g.hash);
        assert_eq!(r[5].parse::<usize>().unwrap(), g.nonzero);
        assert_eq!(r[6].parse::<i64>().unwrap(), g.first);
    }
}
