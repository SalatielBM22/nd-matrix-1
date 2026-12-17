//! Find the harness addresses of one image with an [`Anchors`] table, and write such a table.
//!
//! * `code` anchors: the window must match exactly once; the address is its first word.
//! * `cell` anchors: every witness window that matches exactly once must start at
//!   `ldr rX, [pc, #imm]`; the cell is the literal. Witnesses must agree, and at least two must
//!   be found when the table has two or more (one lost witness is tolerated, a changed one is
//!   not).
//! * the init array: the unique four-word run `[INIT_ENTRY, f1, f2, f3]` of word aligned code
//!   addresses (the table `__rt_lib_init` walks).
//!
//! [`generate`] is the inverse: from a reference image and its hand-found layout (and the same
//! for further images that must give the same windows) it writes the table.

use std::collections::BTreeMap;

use super::anchors::{pick_window, Anchor, Anchors, Kind, LENGTHS, WITNESSES};
use super::scan::{Image, LOAD_BASE};
use super::Layout;

/// EMPIRICAL: first entry of the init array, the start-up code at the image base (`tools/arm_emu.py`
/// `INIT_ENTRY`); the word occurs once in v1.66 and in v1.68, at the head of the 4-entry array.
pub const INIT_ENTRY: u32 = 0xC000_02A4;
/// Names of the `code` anchors (functions and instructions).
pub const CODE_NAMES: [&str; 26] = [
    "flow_control",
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
    "app_thunk",
    "main_loop",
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
];
/// Names of the `cell` anchors (data cells loaded through a literal).
pub const CELL_NAMES: [&str; 3] = ["port_object_ptr", "comm_table", "irq_table"];

/// What [`discover`] found.
#[derive(Debug, Default, Clone)]
pub struct Discovery {
    found: BTreeMap<String, u32>,
    why: BTreeMap<String, String>,
}

impl Discovery {
    /// Address found for the field `name` (see `FIELD_NAMES`).
    pub fn get(&self, name: &str) -> Option<u32> {
        self.found.get(name).copied()
    }

    /// Why `name` was not found.
    pub fn reason(&self, name: &str) -> Option<&str> {
        self.why.get(name).map(String::as_str)
    }

    fn fail(&mut self, name: &str, why: String) {
        self.why.insert(name.to_string(), why);
    }
}

/// Find every field of `anchors` in `image`.
pub fn discover(image: &Image, anchors: &Anchors) -> Discovery {
    let mut d = Discovery::default();
    for name in CODE_NAMES {
        match find_code(image, anchors, name) {
            Ok(a) => {
                d.found.insert(name.to_string(), a);
            }
            Err(e) => d.fail(name, e),
        }
    }
    for name in CELL_NAMES {
        match find_cell(image, anchors, name) {
            Ok(a) => {
                d.found.insert(name.to_string(), a);
            }
            Err(e) => d.fail(name, e),
        }
    }
    match find_init_array(image) {
        Ok(a) => {
            for (i, f) in a.into_iter().enumerate() {
                d.found.insert(format!("init_array{i}"), f);
            }
        }
        Err(e) => {
            for i in 0..4 {
                d.fail(&format!("init_array{i}"), e.clone());
            }
        }
    }
    match d.get("sound_loader") {
        Some(loader) => match find_sound_manager_vtable(image, loader) {
            Ok(vt) => {
                d.found.insert("sound_manager_vtable".into(), vt);
            }
            Err(e) => d.fail("sound_manager_vtable", e),
        },
        None => d.fail("sound_manager_vtable", "sound_loader not found".into()),
    }
    d
}

/// The unique word-aligned occurrence of `sound_loader` in `image` (its vtable slot 0).
pub fn find_sound_manager_vtable(image: &Image, sound_loader: u32) -> Result<u32, String> {
    let hits: Vec<usize> = (0..image.len())
        .filter(|&p| image.word(p) == sound_loader)
        .collect();
    match hits.as_slice() {
        [p] => Ok(Image::addr(*p)),
        [] => Err(format!(
            "sound_loader {sound_loader:#x} not found in vtable"
        )),
        v => Err(format!(
            "sound_loader {sound_loader:#x} appears {} times in image",
            v.len()
        )),
    }
}

fn find_code(image: &Image, anchors: &Anchors, name: &str) -> Result<u32, String> {
    let mut lines = anchors.named(name).filter(|a| a.kind == Kind::Code);
    let a = lines.next().ok_or("no anchor in the table")?;
    match image.find(a.len, a.hash).as_slice() {
        [p] => Ok(Image::addr(*p)),
        [] => Err(format!("window of {} words not found", a.len)),
        v => Err(format!(
            "window of {} words matches {} places",
            a.len,
            v.len()
        )),
    }
}

fn find_cell(image: &Image, anchors: &Anchors, name: &str) -> Result<u32, String> {
    let lines: Vec<&Anchor> = anchors
        .named(name)
        .filter(|a| a.kind == Kind::Cell)
        .collect();
    if lines.is_empty() {
        return Err("no anchor in the table".into());
    }
    let mut values = Vec::new();
    for a in &lines {
        if let [p] = image.find(a.len, a.hash).as_slice() {
            values.push(
                image
                    .ldr_literal(*p)
                    .ok_or("a witness window does not start at a literal load")?,
            );
        }
    }
    let need = lines.len().min(2);
    if values.len() < need {
        return Err(format!(
            "only {} of {} witnesses found",
            values.len(),
            lines.len()
        ));
    }
    if values.iter().any(|&v| v != values[0]) {
        let list: Vec<String> = values.iter().map(|v| format!("{v:#x}")).collect();
        return Err(format!("witnesses disagree: {}", list.join(", ")));
    }
    Ok(values[0])
}

/// The unique `[INIT_ENTRY, f1, f2, f3]` run of word aligned in-image addresses.
pub fn find_init_array(image: &Image) -> Result<[u32; 4], String> {
    let end = LOAD_BASE.saturating_add(4 * image.len() as u32);
    let ok = |a: u32| a & 3 == 0 && (LOAD_BASE + 0x1000..end).contains(&a);
    let runs: Vec<[u32; 4]> = (0..image.len().saturating_sub(3))
        .filter(|&p| image.word(p) == INIT_ENTRY)
        .map(|p| {
            [
                image.word(p),
                image.word(p + 1),
                image.word(p + 2),
                image.word(p + 3),
            ]
        })
        .filter(|r| r[1..].iter().all(|&a| ok(a)) && r[1] != r[2] && r[2] != r[3] && r[1] != r[3])
        .collect();
    match runs.as_slice() {
        [r] => Ok(*r),
        [] => Err(format!(
            "no array starting with {INIT_ENTRY:#x} followed by 3 code addresses"
        )),
        v => Err(format!("{} arrays start with {INIT_ENTRY:#x}", v.len())),
    }
}

/// Write the anchors of `reference` (an image and the layout hand-found for it). Every window
/// must also match exactly once in each of `others`, at the address of that image's layout (a
/// `cell` witness: at a literal load of that image's cell value).
pub fn generate(
    reference: (&Image, &Layout),
    others: &[(&Image, &Layout)],
) -> Result<Anchors, String> {
    let (ref_img, ref_layout) = reference;
    let mut out = Vec::new();
    for name in CODE_NAMES {
        let pos = pos_of(ref_img, ref_layout, name)?;
        let want: Vec<(&Image, usize)> = others
            .iter()
            .map(|&(img, l)| Ok((img, pos_of(img, l, name)?)))
            .collect::<Result<_, String>>()?;
        let (len, hash) = pick_window(ref_img, pos, &want).ok_or_else(|| {
            format!("{name}: no window of {LENGTHS:?} words is unique in every image")
        })?;
        out.push(Anchor {
            kind: Kind::Code,
            name: name.into(),
            len,
            hash,
        });
    }
    for name in CELL_NAMES {
        out.extend(cell_witnesses(ref_img, ref_layout, others, name)?);
    }
    Ok(Anchors(out))
}

fn pos_of(img: &Image, layout: &Layout, name: &str) -> Result<usize, String> {
    let a = layout
        .get(name)
        .ok_or_else(|| format!("{name}: not a layout field"))?;
    img.pos(a)
        .ok_or_else(|| format!("{name}: {a:#x} is outside the image"))
}

fn cell_witnesses(
    ref_img: &Image,
    ref_layout: &Layout,
    others: &[(&Image, &Layout)],
    name: &str,
) -> Result<Vec<Anchor>, String> {
    let value = ref_layout
        .get(name)
        .ok_or_else(|| format!("{name}: not a layout field"))?;
    let cands = ref_img.literal_loads(value);
    // spread the tries over the image: neighbouring loads share code and break together
    let tries = (0..cands.len().min(32)).map(|k| cands[k * cands.len() / cands.len().min(32)]);
    let mut out = Vec::new();
    for pos in tries {
        if out.len() == WITNESSES {
            break;
        }
        let hit = LENGTHS.into_iter().find_map(|len| {
            let hash = ref_img.hash_at(pos, len)?;
            let unique = ref_img.find(len, hash) == [pos];
            let agree = others.iter().all(|&(img, l)| {
                matches!(img.find(len, hash).as_slice(),
                    [q] if l.get(name).is_some_and(|v| img.ldr_literal(*q) == Some(v)))
            });
            (unique && agree).then_some((len, hash))
        });
        if let Some((len, hash)) = hit {
            out.push(Anchor {
                kind: Kind::Cell,
                name: name.into(),
                len,
                hash,
            });
        }
    }
    if out.len() < 2 {
        return Err(format!("{name}: only {} usable witnesses", out.len()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::testimg::fixture;
    use super::*;

    #[test]
    fn an_empty_table_finds_only_the_init_array() {
        let f = fixture(0, 1);
        let d = discover(&Image::new(&f.code), &Anchors::default());
        for n in CODE_NAMES.into_iter().chain(CELL_NAMES) {
            assert_eq!(d.get(n), None, "{n}");
            assert_eq!(d.reason(n), Some("no anchor in the table"), "{n}");
        }
        assert_eq!(d.get("init_array0"), Some(INIT_ENTRY));
        assert_eq!(d.get("init_array3"), f.layout.get("init_array3"));
    }

    #[test]
    fn the_name_lists_cover_every_single_address_field() {
        let mut all: Vec<String> = CODE_NAMES
            .iter()
            .chain(&CELL_NAMES)
            .map(|s| s.to_string())
            .collect();
        all.extend((0..4).map(|i| format!("init_array{i}")));
        all.push("sound_manager_vtable".into());
        all.sort();
        let mut want: Vec<String> = super::super::FIELD_NAMES
            .iter()
            .map(|s| s.to_string())
            .collect();
        want.sort();
        assert_eq!(all, want);
    }
}
