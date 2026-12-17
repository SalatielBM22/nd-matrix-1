//! Firmware addresses of one OS version, found in the image at load time.
//!
//! The OS is recompiled for every release, so each ARM0 function and data cell moves a little
//! (v1.68 vs v1.66: `docs/research/os-1-68-vs-1-66.md`). [`Layout::resolve`] reads them from the
//! image: `anchors.txt` holds, per address, the hash of a window of masked words around it
//! (`scan.rs`), `discover.rs` finds each window, and the result is checked against the reference
//! table of `known.rs` when the image is one of the hand-analysed versions. One code path gives
//! the same `Layout` for v1.66 and v1.68; a new release needs no table when its anchors are
//! found, and an image that is neither found nor in the table is refused with the list of what
//! is missing ([`LayoutError`]).
//!
//! Files: `scan.rs` (masked words and hash), `anchors.rs` (table format, window choice),
//! `discover.rs` (find, structural init array, generator), `known.rs` (reference tables).

mod anchors;
mod discover;
mod known;
mod scan;
#[cfg(test)]
mod testimg;

use std::fmt;

pub use anchors::{Anchor, Anchors, Kind};
pub use discover::{discover, find_init_array, generate, Discovery};
pub use scan::{fnv1a64, Image};

/// Images shorter than this are synthetic test stubs, not an OS: they keep the default layout.
pub const REAL_IMAGE_MIN: usize = 1 << 20;

/// Harness addresses of one OS version (all in the `bank0_CODE` image or its BSS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// OS version of the matching reference table (`166` = v1.66); 0 when the image is in none.
    pub version: u32,
    /// `bank0_CODE.bin` length in bytes.
    pub image_len: usize,
    /// `fnv1a64` of `bank0_CODE.bin`, the key of the reference tables.
    pub image_hash: u64,
    /// DSP flow-control function, stubbed to return 1.
    pub flow_control: u32,
    /// Pointer cell of the DSP port object.
    pub port_object_ptr: u32,
    /// Table of the five DSP comm objects.
    pub comm_table: u32,
    /// `operator new` (bump allocator hook).
    pub operator_new: u32,
    /// The MMU-enable `mcr` skipped by the harness.
    pub mmu_enable_mcr: u32,
    /// DSP download function.
    pub dsp_download: u32,
    /// SPI block download function.
    pub spi_download_block: u32,
    /// Logger.
    pub logger: u32,
    /// Board-config query.
    pub board_config_query: u32,
    /// Display event insert.
    pub event_insert: u32,
    /// Text measure.
    pub text_measure: u32,
    /// SPI transfer (also the SPI N-byte read of the DSP return path).
    pub spi_transfer: u32,
    /// SPI count check.
    pub spi_count_check: u32,
    /// Static initialiser entry points run before the application thunk.
    pub init_array: [u32; 4],
    /// Application entry thunk.
    pub app_thunk: u32,
    /// First instruction of the main loop body.
    pub main_loop: u32,
    /// AINTC handler table.
    pub irq_table: u32,
    /// SPI read of 4 and of 2 bytes (DSP return path).
    pub spi_read4: u32,
    pub spi_read2: u32,
    /// Panel detection routine `[start, end)`.
    pub detect_range: (u32, u32),
    /// Panel wait loop `[start, end]`.
    pub wait_loop: (u32, u32),
    /// Board attach routine.
    pub board_attach: u32,
    /// Sound library file read (`0xC0094EA0` in v1.66).
    pub file_read: u32,
    /// Sound library directory lookup (`0xC0096264` in v1.66).
    pub dir_lookup: u32,
    /// Sound manager load op (`0xC00C0444` in v1.66).
    pub sound_loader: u32,
    /// Sound core select method (`0xC00AAA58` in v1.66).
    pub sound_select: u32,
    /// DSP serial-link GPIO poll PC (`0xC006CD60` in v1.66).
    pub gpio_poll_pc: u32,
    /// Voice-allocation status poll PC (`0xC00B658C` in v1.66).
    pub status_poll_pc: u32,
    /// Vtable word of the two sound manager objects (`0xC02B06D0` in v1.66).
    pub sound_manager_vtable: u32,
}

/// Names of the single-address fields, in struct order; `init_array` is `init_array0..3`.
pub const FIELD_NAMES: [&str; 34] = [
    "flow_control",
    "port_object_ptr",
    "comm_table",
    "operator_new",
    "mmu_enable_mcr",
    "dsp_download",
    "spi_download_block",
    "logger",
    "board_config_query",
    "event_insert",
    "text_measure",
    "spi_transfer",
    "spi_count_check",
    "init_array0",
    "init_array1",
    "init_array2",
    "init_array3",
    "app_thunk",
    "main_loop",
    "irq_table",
    "spi_read4",
    "spi_read2",
    "detect_start",
    "detect_end",
    "wait_start",
    "wait_end",
    "board_attach",
    "file_read",
    "dir_lookup",
    "sound_loader",
    "sound_select",
    "gpio_poll_pc",
    "status_poll_pc",
    "sound_manager_vtable",
];

impl Layout {
    /// Value of the field `name` (one of [`FIELD_NAMES`]).
    pub fn get(&self, name: &str) -> Option<u32> {
        Some(match name {
            "flow_control" => self.flow_control,
            "port_object_ptr" => self.port_object_ptr,
            "comm_table" => self.comm_table,
            "operator_new" => self.operator_new,
            "mmu_enable_mcr" => self.mmu_enable_mcr,
            "dsp_download" => self.dsp_download,
            "spi_download_block" => self.spi_download_block,
            "logger" => self.logger,
            "board_config_query" => self.board_config_query,
            "event_insert" => self.event_insert,
            "text_measure" => self.text_measure,
            "spi_transfer" => self.spi_transfer,
            "spi_count_check" => self.spi_count_check,
            "init_array0" => self.init_array[0],
            "init_array1" => self.init_array[1],
            "init_array2" => self.init_array[2],
            "init_array3" => self.init_array[3],
            "app_thunk" => self.app_thunk,
            "main_loop" => self.main_loop,
            "irq_table" => self.irq_table,
            "spi_read4" => self.spi_read4,
            "spi_read2" => self.spi_read2,
            "detect_start" => self.detect_range.0,
            "detect_end" => self.detect_range.1,
            "wait_start" => self.wait_loop.0,
            "wait_end" => self.wait_loop.1,
            "board_attach" => self.board_attach,
            "file_read" => self.file_read,
            "dir_lookup" => self.dir_lookup,
            "sound_loader" => self.sound_loader,
            "sound_select" => self.sound_select,
            "gpio_poll_pc" => self.gpio_poll_pc,
            "status_poll_pc" => self.status_poll_pc,
            "sound_manager_vtable" => self.sound_manager_vtable,
            _ => return None,
        })
    }

    /// Set the field `name`; `false` for a name that is not in [`FIELD_NAMES`].
    pub fn set(&mut self, name: &str, v: u32) -> bool {
        let slot = match name {
            "flow_control" => &mut self.flow_control,
            "port_object_ptr" => &mut self.port_object_ptr,
            "comm_table" => &mut self.comm_table,
            "operator_new" => &mut self.operator_new,
            "mmu_enable_mcr" => &mut self.mmu_enable_mcr,
            "dsp_download" => &mut self.dsp_download,
            "spi_download_block" => &mut self.spi_download_block,
            "logger" => &mut self.logger,
            "board_config_query" => &mut self.board_config_query,
            "event_insert" => &mut self.event_insert,
            "text_measure" => &mut self.text_measure,
            "spi_transfer" => &mut self.spi_transfer,
            "spi_count_check" => &mut self.spi_count_check,
            "init_array0" => &mut self.init_array[0],
            "init_array1" => &mut self.init_array[1],
            "init_array2" => &mut self.init_array[2],
            "init_array3" => &mut self.init_array[3],
            "app_thunk" => &mut self.app_thunk,
            "main_loop" => &mut self.main_loop,
            "irq_table" => &mut self.irq_table,
            "spi_read4" => &mut self.spi_read4,
            "spi_read2" => &mut self.spi_read2,
            "detect_start" => &mut self.detect_range.0,
            "detect_end" => &mut self.detect_range.1,
            "wait_start" => &mut self.wait_loop.0,
            "wait_end" => &mut self.wait_loop.1,
            "board_attach" => &mut self.board_attach,
            "file_read" => &mut self.file_read,
            "dir_lookup" => &mut self.dir_lookup,
            "sound_loader" => &mut self.sound_loader,
            "sound_select" => &mut self.sound_select,
            "gpio_poll_pc" => &mut self.gpio_poll_pc,
            "status_poll_pc" => &mut self.status_poll_pc,
            "sound_manager_vtable" => &mut self.sound_manager_vtable,
            _ => return false,
        };
        *slot = v;
        true
    }

    /// Fields whose values differ from `other` as `(name, self, other)`.
    pub fn diff(&self, other: &Layout) -> Vec<(&'static str, u32, u32)> {
        FIELD_NAMES
            .into_iter()
            .filter_map(|n| {
                let (a, b) = (self.get(n)?, other.get(n)?);
                (a != b).then_some((n, a, b))
            })
            .collect()
    }
}

/// How the fields of a [`Resolved`] layout were obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Every field found by its anchor.
    Discovered,
    /// Some fields found, the missing ones taken from the reference table of this image hash.
    Mixed,
}

/// A resolved layout and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub layout: Layout,
    pub source: Source,
    /// Fields taken from the table (empty for [`Source::Discovered`]).
    pub from_table: Vec<&'static str>,
}

/// Why an image has no layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutError {
    /// Anchors not found (or ambiguous) and the image is in no reference table.
    NotFound {
        image_len: usize,
        image_hash: u64,
        missing: Vec<(String, String)>,
    },
    /// A known image whose discovered addresses differ from its reference table.
    Disagrees {
        version: u32,
        diffs: Vec<(&'static str, u32, u32)>,
    },
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound {
                image_len,
                image_hash,
                missing,
            } => {
                write!(
                    f,
                    "unsupported Nord OS image: bank0_CODE is {image_len} bytes, fnv1a64 {image_hash:016x}, \
                     not a known version, and {} of the ARM0 harness addresses were not found",
                    missing.len()
                )?;
                for (name, why) in missing {
                    write!(f, "; {name}: {why}")?;
                }
                write!(
                    f,
                    ". Add a reference table to layout/known.rs or regenerate layout/anchors.txt \
                     (`arm-layout anchors`, docs/research/arm-layout-discovery.md)"
                )
            }
            Self::Disagrees { version, diffs } => {
                write!(
                    f,
                    "layout of OS v1.{} disagrees with its reference table:",
                    version % 100
                )?;
                for (n, a, b) in diffs {
                    write!(f, " {n} found {a:#010x} table {b:#010x};")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for LayoutError {}

impl Layout {
    /// The layout of `code` (`bank0_CODE.bin`) with the shipped anchors and reference tables.
    pub fn resolve(code: &[u8]) -> Result<Resolved, LayoutError> {
        Self::resolve_with(code, &Anchors::builtin(), &Self::KNOWN)
    }

    /// [`Layout::resolve`] with explicit anchors and reference tables (tests use synthetic ones).
    pub fn resolve_with(
        code: &[u8],
        anchors: &Anchors,
        known: &[Layout],
    ) -> Result<Resolved, LayoutError> {
        let hash = fnv1a64(code);
        let table = known.iter().find(|l| l.image_hash == hash).copied();
        let d = discover(&Image::new(code), anchors);
        let mut layout = table.unwrap_or(Layout {
            version: 0,
            image_len: code.len(),
            image_hash: hash,
            ..Layout::V166
        });
        let mut from_table = Vec::new();
        let mut missing = Vec::new();
        for name in FIELD_NAMES {
            match (d.get(name), table) {
                (Some(v), _) => {
                    layout.set(name, v);
                }
                (None, Some(_)) => from_table.push(name),
                (None, None) => missing.push((
                    name.to_string(),
                    d.reason(name).unwrap_or("not found").to_string(),
                )),
            }
        }
        if !missing.is_empty() {
            return Err(LayoutError::NotFound {
                image_len: code.len(),
                image_hash: hash,
                missing,
            });
        }
        if let Some(t) = table {
            let diffs = layout.diff(&t);
            if !diffs.is_empty() {
                return Err(LayoutError::Disagrees {
                    version: t.version,
                    diffs,
                });
            }
        }
        let source = if from_table.is_empty() {
            Source::Discovered
        } else {
            Source::Mixed
        };
        Ok(Resolved {
            layout,
            source,
            from_table,
        })
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod display_tests {
    use super::*;

    #[test]
    fn errors_say_what_is_wrong_and_what_to_do() {
        let e = LayoutError::NotFound {
            image_len: 10,
            image_hash: 0xAB,
            missing: vec![("logger".into(), "not found".into())],
        };
        let s = e.to_string();
        assert!(
            s.contains("10 bytes")
                && s.contains("00000000000000ab")
                && s.contains("logger: not found"),
            "{s}"
        );
        assert!(s.contains("arm-layout anchors"));
        let d = LayoutError::Disagrees {
            version: 168,
            diffs: vec![("logger", 1, 2)],
        };
        assert!(
            d.to_string().contains("v1.68") && d.to_string().contains("logger found 0x00000001")
        );
    }
}
