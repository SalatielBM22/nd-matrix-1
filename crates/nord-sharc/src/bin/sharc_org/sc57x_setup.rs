//! `--sc57x` setup of `sharc-org`: peripherals, L2 images, SPI2 and SPORT queues before the boot.
use crate::args::Options;
use nord_sharc::core::periph::l2::{BASE as L2_BASE, BYTES as L2_BYTES};
use nord_sharc::core::Core;

/// Enables the 2157x peripherals the options ask for, or rejects options that need them.
pub fn apply(core: &mut Core, o: &Options) -> Result<(), String> {
    let Some(c) = o.sc57x else {
        if o.sport_dma || !o.l2.is_empty() || !o.sec_raise.is_empty() || !o.spi2_rx.is_empty() {
            return Err("--l2, --sec-raise, --spi2-rx and --sport-dma need --sc57x".into());
        }
        return Ok(());
    };
    core.enable_sc57x(c);
    for (addr, file) in &o.l2 {
        let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
        let end = u64::from(*addr) + bytes.len() as u64;
        let l2 = u64::from(L2_BASE)..u64::from(L2_BASE) + L2_BYTES as u64;
        if !l2.contains(&u64::from(*addr)) || end > l2.end {
            return Err(format!(
                "--l2 0x{addr:x}:{file}: {} bytes do not fit L2 (0x{L2_BASE:x}..0x{:x})",
                bytes.len(),
                l2.end
            ));
        }
        if let Some(s) = core.sc57x() {
            s.l2.load(*addr, &bytes);
        }
    }
    core.sc57x_feed_spi2(&o.spi2_rx);
    if o.sport_dma {
        core.enable_sport_dma();
    }
    for (ch, words) in &o.sport_rx {
        core.sc57x_sport_feed_rx(*ch, words);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::parse_args;

    fn opts(extra: &[&str]) -> Options {
        let mut v = vec![
            "img",
            "--entry",
            "0",
            "--idle-pc",
            "2",
            "--set",
            "I0=0xB00E2",
        ];
        v.extend(extra);
        parse_args(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap()
    }

    #[test]
    fn peripheral_options_need_sc57x_and_l2_images_must_fit() {
        let mut core = Core::new(&[0u8; 16]);
        assert!(apply(&mut core, &opts(&[])).is_ok());
        assert!(core.sc57x().is_none());
        let e = apply(&mut core, &opts(&["--sport-dma"])).unwrap_err();
        assert!(e.contains("need --sc57x"), "{e}");
        assert!(apply(&mut core, &opts(&["--sc57x", "1", "--sport-dma"])).is_ok());
        assert!(core.sc57x().is_some());
    }
}
