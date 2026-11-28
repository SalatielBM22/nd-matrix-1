//! Enabling the generated blocks: installing a set (and its entry bitmap), picking blocks by
//! range or embedded module tag, and the readouts of what is enabled.
use super::{gen, selected_blocks, AotBlock, AotHot, AotHotStats, Core};

impl Core {
    /// Installs `blocks` (any order) as the enabled set and builds the entry bitmap.
    pub(in crate::core) fn aot_install(&mut self, mut blocks: Vec<AotBlock>) {
        blocks.sort_by_key(|b| b.start);
        blocks.dedup_by_key(|b| b.start);
        let (lo, hi) = match (blocks.first(), blocks.last()) {
            (Some(f), Some(l)) => (f.start, l.start),
            _ => {
                self.disable_aot_hot();
                return;
            }
        };
        let span = hi - lo + 1;
        let mut bits = vec![0u64; (span as usize).div_ceil(64)];
        for b in &blocks {
            let o = (b.start - lo) as usize;
            bits[o >> 6] |= 1 << (o & 63);
        }
        (self.aot_lo, self.aot_span, self.aot_bits) = (lo, span, bits.into_boxed_slice());
        self.aot_hot = Some(Box::new(AotHot {
            per_block: vec![AotHotStats::default(); blocks.len()],
            blocks,
            total: AotHotStats::default(),
            fault: None,
        }));
    }

    /// Enables the generated blocks for `ranges` (`(start, last)` instruction starts), failing
    /// when this binary has no generated block for one of them or the loaded code differs from
    /// the code it was generated from. Generated blocks not listed stay off.
    pub fn enable_aot_hot(&mut self, ranges: &[(u32, u32)]) -> Result<(), String> {
        let all = selected_blocks();
        if all.is_empty() {
            return Err("built without a generated AOT block (set NORD_SHARC_AOT_HOT=<file from sharc-aot --hot/--ranges> and rebuild)".into());
        }
        let mut picked = Vec::with_capacity(ranges.len());
        for &(start, last) in ranges {
            let b = all
                .iter()
                .find(|b| (b.start, b.last) == (start, last))
                .ok_or_else(|| format!("no generated block for 0x{start:x}..=0x{last:x}"))?;
            if !self.aot_code_matches(b) {
                return Err(format!(
                    "loaded code at 0x{start:x} differs from the code the block was generated from"
                ));
            }
            picked.push(*b);
        }
        self.aot_install(picked);
        Ok(())
    }

    /// Enables every generated block of the embedded module `tag` (see `build.rs`,
    /// `NORD_SHARC_AOT_HOT=TAG=file;...`), after checking that the loaded code is the code the
    /// blocks were generated from. Returns the number of blocks.
    pub fn enable_aot_tag(&mut self, tag: &str) -> Result<usize, String> {
        let blocks = gen::by_tag(tag).ok_or_else(|| {
            format!(
                "no embedded AOT module {tag:?} (embedded: {:?}; set NORD_SHARC_AOT_HOT=TAG=file;... and rebuild)",
                gen::tags()
            )
        })?;
        if let Some(b) = blocks.iter().find(|b| !self.aot_code_matches(b)) {
            return Err(format!(
                "loaded code at 0x{:x} differs from the code module {tag:?} was generated from",
                b.start
            ));
        }
        self.aot_install(blocks.to_vec());
        Ok(blocks.len())
    }

    /// Tags of the embedded AOT modules.
    pub fn aot_tags() -> Vec<&'static str> {
        gen::tags().to_vec()
    }

    /// Ranges `(start, last)` of every block this binary embeds (empty for a stub build).
    pub fn aot_generated_ranges() -> Vec<(u32, u32)> {
        selected_blocks()
            .iter()
            .map(|b| (b.start, b.last))
            .collect()
    }

    /// Turns the hook off again.
    pub fn disable_aot_hot(&mut self) {
        (self.aot_lo, self.aot_span, self.aot_bits) = (0, 0, Box::default());
        self.aot_hot = None;
    }

    /// `(start, last, steps)` of the enabled blocks, sorted by start.
    pub fn aot_hot_ranges(&self) -> Vec<(u32, u32, u32)> {
        self.aot_hot.as_deref().map_or_else(Vec::new, |h| {
            h.blocks
                .iter()
                .map(|b| (b.start, b.last, b.steps))
                .collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::support::{nop_block, simd_core};
    use super::*;
    use crate::core::support::core_with;

    #[test]
    fn enable_fails_without_generated_block_and_flag_off_run_aot_equals_run() {
        let mut a = core_with(&[0x0001u16; 8]);
        assert!(a.enable_aot_hot(&[(a.pc, a.pc + 1)]).is_err());
        assert!(a.aot_hot_ranges().is_empty());
        let mut b = core_with(&[0x0001u16; 8]);
        a.mode1 |= 1 << 21;
        b.mode1 |= 1 << 21;
        assert_eq!(a.run(8), None);
        assert_eq!(b.run_aot(8), None);
        assert_eq!(a.state_mismatch(&b), None);
        assert_eq!(b.aot_hot_stats(), AotHotStats::default());
        assert!(!b.aot_try(100));
        assert!(Core::aot_generated_ranges().is_empty());
    }

    #[test]
    fn install_sorts_dedups_and_disable_turns_the_hook_off() {
        let mut c = simd_core();
        let (a, b) = (nop_block(c.pc + 8, 2), nop_block(c.pc, 2));
        c.aot_install(vec![a, b, b]);
        let ranges = c.aot_hot_ranges();
        assert_eq!(
            ranges.iter().map(|r| r.0).collect::<Vec<_>>(),
            [c.pc, c.pc + 8]
        );
        assert_eq!((c.aot_lo, c.aot_span), (c.pc, 9));
        c.aot_install(Vec::new());
        assert!(
            c.aot_hot_ranges().is_empty() && c.aot_span == 0,
            "an empty set disables"
        );
        assert!(Core::aot_tags().is_empty() && c.enable_aot_tag("nope").is_err());
    }
}
