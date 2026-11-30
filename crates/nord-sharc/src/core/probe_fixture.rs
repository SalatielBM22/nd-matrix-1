//! Runs a simulator probe (`docs/research/sharc-seq/*_fixture.txt`, made by `dxe2fixture.py`)
//! on a [`Core`] so a test can compare the output array with the measured one.
//!
//! The fixture holds the probe's machine code (short-word parcels), the entry and exit address
//! (the instruction where the C wrapper's `leaf_exit` starts), the output array and an optional
//! fill word for it. The code is exactly what ran on the CCES ADSP-21489 simulator, so any
//! instruction the model does not know shows up here as a fault.
use super::isa::ISA_BASE;
use super::Core;

/// A parsed fixture.
pub struct Fixture {
    pub entry: u32,
    pub exit: u32,
    pub out: u32,
    pub words: usize,
    pub fill: u32,
    /// Parcels as the core stores them (little-endian halves).
    code: Vec<(u32, Vec<u8>)>,
    dm: Vec<(u32, u32)>,
    /// 48-bit ISA words (`nw ADDR hex` lines, 6 bytes per word as stored): the vector table.
    nw: Vec<(u32, [u8; 6])>,
    /// Named addresses (`sym NAME ADDR` lines), e.g. the census probe's `_slot`.
    pub syms: Vec<(String, u32)>,
}

impl Fixture {
    pub fn parse(text: &str) -> Fixture {
        let hex = |s: &str| u32::from_str_radix(s, 16).unwrap_or(0);
        let mut f = Fixture {
            entry: 0,
            exit: 0,
            out: 0,
            words: 0,
            fill: 0,
            code: Vec::new(),
            dm: Vec::new(),
            nw: Vec::new(),
            syms: Vec::new(),
        };
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let t: Vec<&str> = line.split_whitespace().collect();
            match t.as_slice() {
                ["entry", a] => f.entry = hex(a),
                ["exit", a] => f.exit = hex(a),
                ["fill", w] => f.fill = hex(w),
                ["out", a, n] => (f.out, f.words) = (hex(a), n.parse().unwrap_or(0)),
                ["code", a, bytes] => {
                    let b = (0..bytes.len() / 4)
                        .flat_map(|i| {
                            let parcel =
                                u16::from_str_radix(&bytes[4 * i..4 * i + 4], 16).unwrap_or(0);
                            parcel.to_le_bytes()
                        })
                        .collect();
                    f.code.push((hex(a), b));
                }
                ["nw", a, bytes] if bytes.len() == 12 => {
                    let mut w = [0u8; 6];
                    for (i, b) in w.iter_mut().enumerate() {
                        *b = u8::from_str_radix(&bytes[2 * i..2 * i + 2], 16).unwrap_or(0);
                    }
                    f.nw.push((hex(a), w));
                }
                ["dm", a, w] => f.dm.push((hex(a), hex(w))),
                ["sym", n, a] => f.syms.push(((*n).to_string(), hex(a))),
                _ => {}
            }
        }
        f
    }

    /// Address of the named symbol.
    pub fn sym(&self, name: &str) -> Option<u32> {
        self.syms.iter().find(|(n, _)| n == name).map(|(_, a)| *a)
    }

    /// Loads the ISA words (if any) as the core's ISA image, which also switches it to ISA mode.
    fn load_nw(&self, c: &mut Core) {
        let Some(top) = self.nw.iter().map(|(a, _)| *a).max() else {
            return;
        };
        let mut image = vec![0u8; 6 * (top - ISA_BASE + 1) as usize];
        for (a, w) in &self.nw {
            let o = 6 * (a - ISA_BASE) as usize;
            image[o..o + 6].copy_from_slice(w);
        }
        c.load_isa(&image);
    }

    /// Writes the fixture's code and data into `c` without running it.
    pub fn load(&self, c: &mut Core) -> Result<(), String> {
        self.load_nw(c);
        for (a, bytes) in &self.code {
            let o = *a as usize * 2;
            c.sram[o..o + bytes.len()].copy_from_slice(bytes);
        }
        for (a, w) in &self.dm {
            c.dm_write(*a, *w).map_err(|e| format!("dm write {e:x}"))?;
        }
        Ok(())
    }

    /// Loads the fixture into `c`, runs from `entry` to `exit` (at most `max_steps`
    /// instructions) and returns the output array.
    pub fn run(&self, c: &mut Core, max_steps: usize) -> Result<Vec<u32>, String> {
        self.load_nw(c);
        for (a, bytes) in &self.code {
            let o = *a as usize * 2;
            c.sram[o..o + bytes.len()].copy_from_slice(bytes);
        }
        for (a, w) in &self.dm {
            c.dm_write(*a, *w).map_err(|e| format!("dm write {e:x}"))?;
        }
        for i in 0..self.words as u32 {
            c.dm_write(self.out + i, self.fill)
                .map_err(|e| format!("out write {e:x}"))?;
        }
        c.pc = self.entry;
        c.r[4] = self.out;
        let mut steps = 0;
        while c.pc != self.exit {
            c.step()
                .map_err(|e| format!("pc {:x} after {steps} steps: {e:?}", c.pc))?;
            steps += 1;
            if steps > max_steps {
                return Err(format!("no exit after {max_steps} steps, pc {:x}", c.pc));
            }
        }
        (0..self.words as u32)
            .map(|i| {
                c.dm_read(self.out + i)
                    .map_err(|e| format!("out read {e:x}"))
            })
            .collect()
    }
}

/// The measured output array of a probe (one hex word per line).
pub fn measured(text: &str) -> Vec<u32> {
    text.lines()
        .filter_map(|l| u32::from_str_radix(l.trim().trim_start_matches("0x"), 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_runs_a_tiny_fixture() {
        // `r0 = 0xD0E5; dm(0xB2000) = r0;` is not hand-encodable here, so run an empty program:
        // entry == exit returns the (filled) array.
        let f = Fixture::parse("entry 124300\nexit 124300\nout b2000 2\nfill 5\n");
        let mut c = Core::new(&[]);
        assert_eq!(f.run(&mut c, 10), Ok(vec![5, 5]));
        assert_eq!(measured("0x00000001\n0xFFFFFFFF\n"), vec![1, u32::MAX]);
    }

    #[test]
    fn nw_lines_become_the_isa_vector_table() {
        let f = Fixture::parse(
            "entry 124300
exit 124300
out b2000 1
nw 8c001 0b3e00000000
",
        );
        let mut c = Core::new(&[]);
        f.load(&mut c).unwrap();
        assert_eq!(
            c.isa_word(ISA_BASE + 1),
            Some(0x3e0b),
            "least significant byte first"
        );
        assert_eq!(c.isa_word(ISA_BASE), Some(0), "words before it are zero");
    }
}
