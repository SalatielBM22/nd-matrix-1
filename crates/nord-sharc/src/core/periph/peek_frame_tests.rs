//! The SPI2 peek-port ring as the ORG Core1 image writes it (D385): only the first of the three RX
//! descriptors carries `TRIG`, so a 3-word ARM frame yields one 3-word reply.
//!
//! Provenance of the typed-in words: EMPIRICAL (local image), read from `core1_l2.bin` of
//! `python tools/ns4_dsp_ldr.py ORG.bin --sram DIR` at `0x20004160..0x2000418C` (command in
//! `docs/research/sharc-spi2-peek-chain.md`); register offsets and CFG bits VERIFIED against the
//! CCES header (see `spi2.rs`, `dma.rs`). The 3-word frame size is ASSUMED from `dsp-rx-protocol.md`
//! (3 RX units per reply). This test is a pin that passed on its first run, not a failing-first
//! test; it fails if descriptor 2 or 3 gets `TRIG` back (left 6, right 3 words).
use crate::core::Core;

/// CFG words of the three RX descriptors in the image (EMPIRICAL, local image).
pub(super) const IMAGE_RX_CFG: [u32; 3] = [0x424223, 0x24223, 0x24223];

/// Writes the ORG Core1 SPI2 peek-port set-up of `docs/research/dsp-rx-protocol.md` section 2 with the
/// given RX descriptor CFG words: RX ring, TX descriptor, reply word and the register script.
pub(super) fn org_setup(c: &mut Core, cfg: [u32; 3]) {
    let ring = [
        (0x2000_4160u32, 0x2000_416Cu32),
        (0x2000_416C, 0x2000_4178),
        (0x2000_4178, 0x2000_4160),
    ];
    for ((a, n), cfg) in ring.into_iter().zip(cfg) {
        for (k, w) in [n, 0x2000_418C, cfg].into_iter().enumerate() {
            c.dm_write(a + 4 * k as u32, w).unwrap();
        }
    }
    // TX descriptor {next = itself, ADDRSTART = [0x2000418C] = 0x20004184}; reply words at 0x20004184
    c.dm_write(0x2000_4188, 0x2000_4188).unwrap();
    c.dm_write(0x2000_418C, 0x2000_4184).unwrap();
    c.dm_write(0x2000_4184, 0xCAFE_BABE).unwrap();
    for (a, v) in [
        (0x3108_A070, 0x21), // TRU0_SSR28 = SPI2 RX DMA master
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
    org_setup(&mut c, IMAGE_RX_CFG);
    c.sc57x_feed_spi2(&[0x2000_5000]);
    let n = |c: &mut Core| c.sc57x().unwrap().spi2.tx_out.len();
    assert_eq!(n(&mut c), 3, "first word triggers the reply");
    c.sc57x_feed_spi2(&[1, 2]);
    assert_eq!(
        n(&mut c),
        3,
        "words 2 and 3 land on descriptors without TRIG"
    );
    c.sc57x_feed_spi2(&[0x2000_6000]);
    assert_eq!(n(&mut c), 6, "ring wrapped to the TRIG descriptor");
}

#[test]
fn the_helper_writes_the_given_cfg_words() {
    let mut c = Core::new(&[]);
    c.enable_sc57x(0);
    org_setup(&mut c, [1, 2, 3]);
    assert_eq!(c.dm_read(0x2000_4168), Ok(1));
    assert_eq!(c.dm_read(0x2000_4174), Ok(2));
    assert_eq!(c.dm_read(0x2000_4180), Ok(3));
}
