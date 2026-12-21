//! SPORT DMA, `--l2`, `--rx-irq` and `--sport-rx` through the `sharc-org` driver.
use crate::run;
use crate::tests::{args, tiny_image};

#[test]
fn sport_dma_reports_the_words_a_transmit_channel_read_and_needs_sc57x() {
    let img = tiny_image("nord_sharc_org_sport_test.bin");
    let base = [
        &img[..],
        "--entry",
        "0x120000",
        "--boot",
        "0",
        "--idle-pc",
        "0x120002",
        "--set",
        "I0=0xB00E2",
        "--max-pass-steps",
        "10",
    ];
    let mut a: Vec<&str> = base.to_vec();
    a.push("--sport-dma");
    assert!(run(&args(&a)).is_err(), "--sport-dma without --sc57x");
    // SPORT2A (DMA4): two words of DM(0xB0010) of core 2 through the global byte view
    a.extend([
        "--sc57x",
        "2",
        "--pre",
        "0xB0010=0x11",
        "--pre",
        "0xB0011=0x12",
        "--pre",
        "0x31022204=0x28AC0040",
        "--pre",
        "0x3102220C=2",
        "--pre",
        "0x31022210=4",
        "--pre",
        "0x31022208=0x221",
    ]);
    let text = run(&args(&a)).unwrap();
    assert!(text.contains("sport 4 tx 2 words: 11 12"), "{text}");
}

#[test]
fn l2_images_must_fit_rx_irq_names_follow_the_core_and_sport_receive_shows_in_the_diff() {
    let img = tiny_image("nord_sharc_org_sport2_test.bin");
    let l2 = std::env::temp_dir().join("nord_sharc_org_l2_test.bin");
    std::fs::write(&l2, [0u8; 8]).unwrap();
    let base = [
        &img[..],
        "--entry",
        "0x120000",
        "--boot",
        "0",
        "--idle-pc",
        "0x120002",
        "--set",
        "I0=0xB00E2",
        "--max-pass-steps",
        "10",
        "--sc57x",
        "1",
    ];
    let mut a: Vec<&str> = base.to_vec();
    let spec = format!("0x200ffffc:{}", l2.to_string_lossy());
    a.extend(["--l2", &spec]);
    let e = run(&args(&a)).unwrap_err();
    assert!(e.contains("do not fit L2"), "{e}");
    // names resolve with the 2157x table once --sc57x is given
    for name in ["TMZHI:1", "SECI:1"] {
        let mut a: Vec<&str> = base.to_vec();
        a.extend(["--rx-irq", name]);
        let r = run(&args(&a));
        assert!(
            r.as_ref().err().is_none_or(|e| !e.contains("bad --rx-irq")),
            "{name}: {r:?}"
        );
    }
    // SPORT2B (channel 5) receive: two words into DM(0xB0010..) of core 1 through the global view
    let mut a: Vec<&str> = base.to_vec();
    a.extend([
        "--sport-dma",
        "--sport-rx",
        "5:0x31,0x32",
        "--diff",
        "0xB0010:0xB0011",
        "--pre",
        "0x31022284=0x282C0040",
        "--pre",
        "0x3102228C=2",
        "--pre",
        "0x31022290=4",
        "--pre",
        "0x31022288=0x223",
    ]);
    let text = run(&args(&a)).unwrap();
    assert!(text.contains("DM(0xb0010) +2: 31 32"), "{text}");
}
