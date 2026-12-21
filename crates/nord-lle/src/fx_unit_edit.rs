//! `NS4_LLE_FX_EDIT=ID=VALUE[,ID=VALUE...]` (opt-in, default off): effect edits delivered to the
//! 12 FX unit objects of the booted ARM, so the firmware's own stage pump installs the stages of
//! those effects (`docs/research/lle-program-reverb.md`).
//!
//! The panel model has no Reverb switch (`lle-fx-stage-install.md` round 40), so the edit path is
//! the one the firmware dispatches itself: `0xC00CC4F0 (unit, 0, id, &value)` after the value is
//! written to the unit's value cell. With empty stage pools (rounds 8 and 9) the pump skipped the
//! requested tasks; with `NS4_LLE_BOOT_POOLS=1` ([`crate::boot_pools`]) it installs them.

use nord_arm::machine::Machine;

/// VERIFIED (`tools/fx_clients.py`, `docs/research/fx-contexts.md` s2): vtable of the FX unit
/// objects (`0xC01155EC` constructor), the unit index at `+0x10`.
pub const UNIT_VTABLE: u32 = 0xC02B_AD68;
/// VERIFIED (`tools/arm_edit_capture.py` `DISPATCH`): the edit dispatch `(store, 0, id, &value)`.
const DISPATCH: u32 = 0xC00C_C4F0;
/// VERIFIED (same file): the store's parent at `+0x14`, the value table pointer at
/// `parent - 0x9C`, value cells at `[[[[P] + 4 id]]]`.
const PARENT: u32 = 0x14;
/// VERIFIED (`docs/research/fx-contexts.md` s2): the unit index `L` of a unit object.
pub const UNIT_INDEX: u32 = 0x10;
const TABLE: u32 = 0x9C;
/// Heap window scanned for the units (`fx_install_at::UNIT_SCAN`).
const SCAN: std::ops::Range<u32> = 0x9100_0000..0x9140_0000;
/// Scratch page the dispatch reads its value pointer from (`arm_edit_capture.SCRATCH`).
const SCRATCH: u32 = 0x9800_0000;
/// Instruction budget of one dispatch.
const BUDGET: u64 = 20_000_000;

/// One edit: firmware edit id (`docs/research/arm-edit-params.csv`) and the raw cell word
/// (integer for small ranges, `value << 16` for Q16.16 ranges such as `kRvbAmt`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edit {
    pub id: u32,
    pub value: u32,
}

/// Parses `ID=VALUE,...` (`ID` hex, `VALUE` decimal); an error names the bad item.
pub fn parse(spec: &str) -> Result<Vec<Edit>, String> {
    spec.split(',')
        .filter(|s| !s.is_empty())
        .map(|item| {
            let (id, v) = item
                .split_once('=')
                .ok_or(format!("NS4_LLE_FX_EDIT item {item:?}: want ID=VALUE"))?;
            let id = u32::from_str_radix(id.trim().trim_start_matches("0x"), 16)
                .map_err(|e| format!("NS4_LLE_FX_EDIT item {item:?}: id: {e}"))?;
            let value = v
                .trim()
                .parse()
                .map_err(|e| format!("NS4_LLE_FX_EDIT item {item:?}: value: {e}"))?;
            Ok(Edit { id, value })
        })
        .collect()
}

/// The edits of `NS4_LLE_FX_EDIT`; unset is none, a malformed text is none too (off).
pub fn from_env() -> Vec<Edit> {
    std::env::var("NS4_LLE_FX_EDIT")
        .ok()
        .and_then(|v| parse(&v).ok())
        .unwrap_or_default()
}

/// Addresses of the FX unit objects in the heap.
pub fn find_units(m: &mut Machine) -> Vec<u32> {
    let mut out = Vec::new();
    let mut a = SCAN.start;
    while a < SCAN.end {
        if m.read32(a) == UNIT_VTABLE {
            out.push(a);
        }
        a += 4;
    }
    out
}

/// The value cell of `id` in `unit`, or `None` when the unit does not own it.
pub fn value_cell(m: &mut Machine, unit: u32, id: u32) -> Option<u32> {
    let parent = m.read32(unit.wrapping_add(PARENT));
    let head = m.read32(parent.wrapping_sub(TABLE));
    let table = m.read32(head);
    let array = m.read32(table.wrapping_add(4 * id));
    let cells = if array == 0 { 0 } else { m.read32(array) };
    (cells != 0).then_some(cells)
}

/// The units of `units` whose index is in `only` (`None`: all of them).
pub fn selected(m: &mut Machine, units: &[u32], only: Option<&[u32]>) -> Vec<u32> {
    units
        .iter()
        .copied()
        .filter(|&u| only.is_none_or(|l| l.contains(&m.read32(u.wrapping_add(UNIT_INDEX)))))
        .collect()
}

/// Writes every edit into the value cell of every unit that owns it and runs the firmware
/// dispatch on it. Returns the number of dispatches.
pub fn apply(m: &mut Machine, edits: &[Edit]) -> usize {
    apply_to(m, edits, None)
}

/// [`apply`] limited to the units whose index is in `only`.
pub fn apply_to(m: &mut Machine, edits: &[Edit], only: Option<&[u32]>) -> usize {
    if edits.is_empty() {
        return 0;
    }
    m.bus.mem.map(SCRATCH, 0x1000);
    let found = find_units(m);
    let units = selected(m, &found, only);
    let mut n = 0;
    for e in edits {
        for &u in &units {
            let Some(cell) = value_cell(m, u, e.id) else {
                continue;
            };
            m.write32(cell, e.value);
            m.write32(SCRATCH, e.value);
            m.call_preserving(DISPATCH, &[u, 0, e.id, SCRATCH], BUDGET);
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edit_text_parses_hex_ids_and_decimal_values() {
        assert_eq!(
            parse("1B8=1,0x1BA=3,1BC=4194304"),
            Ok(vec![
                Edit {
                    id: 0x1B8,
                    value: 1
                },
                Edit {
                    id: 0x1BA,
                    value: 3
                },
                Edit {
                    id: 0x1BC,
                    value: 4_194_304
                },
            ])
        );
        assert_eq!(parse(""), Ok(vec![]));
    }

    #[test]
    fn a_bad_item_is_named() {
        assert!(parse("1B8").unwrap_err().contains("want ID=VALUE"));
        assert!(parse("zz=1").unwrap_err().contains("id"));
        assert!(parse("1B8=x").unwrap_err().contains("value"));
    }

    /// Lays out `[unit+0x14] = parent`, `[parent-0x9C] = P`, `[P] = table`, `[table+4 id] = arr`,
    /// `[arr] = cells` in mapped memory.
    fn fixture(m: &mut Machine, id: u32, with_cell: bool) -> u32 {
        m.bus.mem.map(0x9100_0000, 0x4000);
        let (unit, parent, p, table, arr, cells) = (
            0x9100_0000u32,
            0x9100_1100,
            0x9100_2000,
            0x9100_2100,
            0x9100_2200,
            0x9100_2300,
        );
        m.write32(unit, UNIT_VTABLE);
        m.write32(unit + PARENT, parent);
        m.write32(parent - TABLE, p);
        m.write32(p, table);
        if with_cell {
            m.write32(table + 4 * id, arr);
            m.write32(arr, cells);
        }
        cells
    }

    #[test]
    fn a_unit_is_found_by_its_vtable_and_its_cell_by_the_table_walk() {
        let mut m = Machine::new();
        let cells = fixture(&mut m, 0x1B8, true);
        assert_eq!(find_units(&mut m), vec![0x9100_0000]);
        assert_eq!(value_cell(&mut m, 0x9100_0000, 0x1B8), Some(cells));
    }

    #[test]
    fn a_unit_filter_limits_the_dispatch_to_the_listed_unit_indices() {
        let mut m = Machine::new();
        let cells = fixture(&mut m, 0x1B8, true);
        m.write32(0x9100_0000 + UNIT_INDEX, 3);
        let edits = [Edit {
            id: 0x1B8,
            value: 1,
        }];
        assert_eq!(apply_to(&mut m, &edits, Some(&[0, 1])), 0);
        assert_eq!(
            m.read32(cells),
            0,
            "the cell of a skipped unit is not written"
        );
        assert_eq!(selected(&mut m, &[0x9100_0000], Some(&[3])), [0x9100_0000]);
        assert_eq!(selected(&mut m, &[0x9100_0000], None), [0x9100_0000]);
    }

    #[test]
    fn an_id_the_unit_does_not_own_has_no_cell_and_no_dispatch() {
        let mut m = Machine::new();
        fixture(&mut m, 0x1B8, false);
        assert_eq!(value_cell(&mut m, 0x9100_0000, 0x1B8), None);
        let edits = [Edit {
            id: 0x1B8,
            value: 1,
        }];
        assert_eq!(apply(&mut m, &edits), 0);
        assert_eq!(apply(&mut m, &[]), 0);
    }
}
