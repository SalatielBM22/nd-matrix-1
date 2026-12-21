//! Opt-in log of writes into the other core's data window (`0x28xxxxxx` core aliases).
//!
//! On the ADSP-21571 a core reaches the other core's L1 through the global map: word address
//! `0x0A200000 + w` (byte `0x28800000 + 4 * w`) is the other core's `DM(w)`.
//! VERIFIED: `docs/research/lle-fx-stage-install.md` round 42/43: the PNO core 1 transmit
//! descriptors read byte `0x28AC0000` / `0x28B00000` (= `DM 0xB0000` / `0xC0000` of the other
//! core) and its lane buffer `DM(0xB0159)` holds `0x0A2C00C8`, byte `0x28B00320`.
//! ASSUMED: the base `0x0A200000` is the same for every core pair (only the PNO pair is checked).
//!
//! The model keeps one private memory per core, so a write in the window only reaches the sparse
//! store of the writer. With a log range set, [`Core::dm_write`] also records the write and the
//! engine moves it into the other chip with [`Core::take_window_writes`].
use super::Core;
use std::ops::Range;

impl Core {
    /// Logs every device-store write whose address lies in `range` (`None` = off, the default).
    pub fn set_window_log(&mut self, range: Option<Range<u32>>) {
        self.window = range;
        self.window_log.clear();
    }

    /// Records a write at `addr` when it lies in the logged window; returns whether it did.
    pub(super) fn log_window_write(&mut self, addr: u32, value: u32) -> bool {
        match &self.window {
            Some(r) if r.contains(&addr) => {
                self.window_log.push((addr, value));
                true
            }
            _ => false,
        }
    }

    /// Starts (or stops, clearing the set) recording which window addresses the core reads.
    /// Needs [`Core::set_window_log`] for the range. Default off.
    pub fn set_window_read_log(&mut self, on: bool) {
        self.window_reads = on.then(Default::default);
    }

    /// Records a read at `addr` when read logging is on and the address lies in the window.
    pub(super) fn log_window_read(&mut self, addr: u32) {
        if let (Some(set), Some(r)) = (&mut self.window_reads, &self.window) {
            if r.contains(&addr) {
                set.insert(addr);
            }
        }
    }

    /// Window addresses read so far, ascending (empty when read logging is off).
    pub fn window_read_addrs(&self) -> Vec<u32> {
        self.window_reads
            .as_ref()
            .map(|s| s.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Stores `value` at a window address without logging it as a write (the mirrored value of the
    /// other core's word, seen by the next read).
    pub fn set_window_word(&mut self, addr: u32, value: u32) {
        self.device.insert(addr, value);
    }

    /// Moves the logged `(addr, value)` writes since the last call out, in write order.
    pub fn take_window_writes(&mut self) -> Vec<(u32, u32)> {
        std::mem::take(&mut self.window_log)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_are_logged_only_when_asked_and_a_mirrored_word_is_not_a_write() {
        let mut c = Core::new(&[]);
        c.set_window_log(Some(0x0A20_0000..0x0A30_0000));
        let _ = c.dm_read(0x0A2C_00C8);
        assert!(c.window_read_addrs().is_empty(), "off by default");
        c.set_window_read_log(true);
        let _ = c.dm_read(0x0A2C_00C8);
        let _ = c.dm_read(0x0804_0000);
        assert_eq!(c.window_read_addrs(), vec![0x0A2C_00C8]);
        c.set_window_word(0x0A2C_00C8, 77);
        assert_eq!(c.dm_read(0x0A2C_00C8), Ok(77));
        assert!(c.take_window_writes().is_empty());
    }

    #[test]
    fn writes_in_the_window_are_logged_in_order_and_others_are_not() {
        let mut c = Core::new(&[]);
        let _ = c.dm_write(0x0A2C_00C8, 1);
        assert!(c.take_window_writes().is_empty(), "off by default");
        c.set_window_log(Some(0x0A20_0000..0x0A30_0000));
        let _ = c.dm_write(0x0A2C_00C8, 7);
        let _ = c.dm_write(0x0A2C_00C8, 9);
        let _ = c.dm_write(0x0804_0000, 5);
        assert_eq!(
            c.take_window_writes(),
            vec![(0x0A2C_00C8, 7), (0x0A2C_00C8, 9)]
        );
        assert!(c.take_window_writes().is_empty());
    }
}
