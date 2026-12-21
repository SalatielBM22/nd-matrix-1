//! The SPI2 peek-port ring exactly as the ORG Core1 image writes it (D385): only the first of the
//! three RX descriptors carries `TRIG`, so a 3-word ARM frame yields one 3-word reply.
//!
//! Source of the ring words: `core1_l2.bin` of `python tools/ns4_dsp_ldr.py ORG.bin --sram DIR`,
//! `0x20004160..0x2000418C` (command in `docs/research/sharc-spi2-peek-chain.md`); the words are
//! typed in here as synthetic test data, no image bytes are read.
use crate::core::Core;

/// RX ring `{next, ADDRSTART, CFG}` with the CFG words of the image: `0x424223`, `0x24223`, `0x24223`.
fn org_ring(c: &mut Core) {
    let ring = [
        (0x2000_4160u32, 0x2000_416Cu32, 0x424223u32),
        (0x2000_416C, 0x2000_4178, 0x24223),
        (0x2000_4178, 0x2000_4160, 0x24223),
    ];
    for (a, n, cfg) in ring {
        for (k, w) in [n, 0x2000_418C, cfg].into_iter().enumerate() {
            c.dm_write(a + 4 * k as u32, w).unwrap();
        }
    }
    c.dm_write(0x2000_4188, 0x2000_4188).unwrap();
    c.dm_write(0x2000_418C, 0x2000_4184).unwrap();
    c.dm_write(0x2000_4184, 0xCAFE_BABE).unwrap();
    for (a, v) in [
        (0x3108_A070, 0x21),
        (0x3104_4004, 0x6511),
        (0x3104_6200, 0x2000_4188),
        (0x3104_6208, 0x1C220),
        (0x3104_620C, 3),
        (0x3104_6210, 4),
        (0x3104_6208, 0x1C221),
        (0x3104_6280, 0x2000_4160),
        (0x3104_6288, 0x424222),
        (0x3104_628C, 1),
        (0x3104_6288, 0x424223),
    ] {
        c.dm_write(a, v).unwrap();
    }
}

#[test]
fn a_three_word_frame_gets_one_three_word_reply() {
    let mut c = Core::new(&[]);
    c.enable_sc57x(0);
    org_ring(&mut c);
    c.sc57x_feed_spi2(&[0x2000_5000]);
    assert_eq!(
        c.sc57x().unwrap().spi2.tx_out.len(),
        3,
        "first word triggers the reply"
    );
    c.sc57x_feed_spi2(&[1, 2]);
    assert_eq!(
        c.sc57x().unwrap().spi2.tx_out.len(),
        3,
        "words 2 and 3 land on descriptors without TRIG: no further reply"
    );
    c.sc57x_feed_spi2(&[0x2000_6000]);
    assert_eq!(
        c.sc57x().unwrap().spi2.tx_out.len(),
        6,
        "ring wrapped to the TRIG descriptor"
    );
}
