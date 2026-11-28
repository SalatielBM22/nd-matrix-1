//! Resolve and discovery tests on synthetic images (`testimg.rs`).

use super::discover::{discover, find_init_array, generate, CELL_NAMES};
use super::testimg::{fixture, witness_pos, Fixture, WITNESS_COUNT};
use super::*;

fn table(a: &Fixture, b: &Fixture) -> Anchors {
    generate(
        (&Image::new(&a.code), &a.layout),
        &[(&Image::new(&b.code), &b.layout)],
    )
    .unwrap()
}

fn pair() -> (Fixture, Fixture, Anchors) {
    let (a, b) = (fixture(0, 1), fixture(37, 2));
    let t = table(&a, &b);
    (a, b, t)
}

#[test]
fn generated_anchors_find_the_planted_layout_in_both_versions() {
    let (a, b, t) = pair();
    for f in [&a, &b] {
        let d = discover(&Image::new(&f.code), &t);
        for n in FIELD_NAMES {
            assert_eq!(d.get(n), f.layout.get(n), "{n}: {:?}", d.reason(n));
        }
    }
    // 20 code lines and 4 witnesses for each of the 3 cells
    assert_eq!(t.0.len(), 20 + 3 * WITNESS_COUNT);
    assert_eq!(Anchors::parse(&t.render()).unwrap(), t);
}

#[test]
fn an_unknown_version_resolves_by_discovery_alone() {
    let (a, b, t) = pair();
    let c = fixture(91, 3); // a third recompile the table was not made from
    let r = Layout::resolve_with(&c.code, &t, &[a.layout, b.layout]).unwrap();
    assert_eq!(r.source, Source::Discovered);
    assert_eq!(
        (r.layout.version, r.layout.image_hash),
        (0, c.layout.image_hash)
    );
    assert!(r.layout.diff(&c.layout).is_empty());
}

#[test]
fn a_known_image_must_match_its_table() {
    let (a, _, t) = pair();
    let mut wrong = a.layout;
    wrong.logger += 4;
    wrong.version = 166;
    let e = Layout::resolve_with(&a.code, &t, &[wrong]).unwrap_err();
    assert!(
        matches!(&e, LayoutError::Disagrees { diffs, .. } if diffs.len() == 1),
        "{e}"
    );
    assert!(e.to_string().contains("logger"));
}

#[test]
fn a_missing_field_of_a_known_image_comes_from_its_table() {
    let (a, _, mut t) = pair();
    t.0.retain(|x| x.name != "logger");
    let mut known = a.layout;
    known.version = 166;
    let r = Layout::resolve_with(&a.code, &t, &[known]).unwrap();
    assert_eq!(
        (r.source, r.from_table.clone()),
        (Source::Mixed, vec!["logger"])
    );
    assert_eq!(r.layout.logger, a.layout.logger);
    assert_eq!(r.layout.version, 166);
}

#[test]
fn an_unknown_image_with_a_missing_field_is_refused_with_the_list() {
    let (_, b, mut t) = pair();
    t.0.retain(|x| x.name != "logger");
    let e = Layout::resolve_with(&b.code, &t, &[]).unwrap_err();
    let s = e.to_string();
    assert!(
        s.contains("unsupported Nord OS image") && s.contains("logger: no anchor"),
        "{s}"
    );
    assert!(s.contains(&format!("{:016x}", b.layout.image_hash)));
}

#[test]
fn a_repeated_window_is_ambiguous_not_guessed() {
    let (_, b, t) = pair();
    let mut code = b.code.clone();
    // copy the planted flow_control body (and its neighbours) a second time
    let at = (b.layout.flow_control - 0xC000_0000) as usize;
    let copy = code[at..at + 64].to_vec();
    code[at + 4096..at + 4096 + 64].copy_from_slice(&copy);
    let d = discover(&Image::new(&code), &t);
    assert_eq!(d.get("flow_control"), None);
    assert!(d
        .reason("flow_control")
        .unwrap()
        .contains("matches 2 places"));
}

#[test]
fn one_lost_witness_is_tolerated_a_disagreeing_one_is_not() {
    let (_, b, t) = pair();
    // overwrite witness 0 of the first cell: lost
    let mut code = b.code.clone();
    let p = 4 * witness_pos(0, 0, 37);
    code[p + 8..p + 12].copy_from_slice(&0xE1A0_0000u32.to_le_bytes());
    let d = discover(&Image::new(&code), &t);
    assert_eq!(d.get(CELL_NAMES[0]), b.layout.get(CELL_NAMES[0]));
    // change the literal of witness 1 to another value: the vote splits
    let q = 4 * (witness_pos(0, 1, 37) + 3);
    code[q..q + 4].copy_from_slice(&0xC051_2340u32.to_le_bytes());
    let d = discover(&Image::new(&code), &t);
    assert_eq!(d.get(CELL_NAMES[0]), None);
    assert!(d.reason(CELL_NAMES[0]).unwrap().contains("disagree"));
    // a cell with all witnesses lost is not found
    let mut code2 = b.code.clone();
    for k in 0..WITNESS_COUNT {
        let p = 4 * witness_pos(1, k, 37);
        code2[p + 8..p + 12].copy_from_slice(&0xE1A0_0000u32.to_le_bytes());
    }
    let d = discover(&Image::new(&code2), &t);
    assert!(d.reason(CELL_NAMES[1]).unwrap().contains("only 0 of 4"));
}

#[test]
fn the_init_array_is_found_by_structure_and_refused_when_absent_or_repeated() {
    let (a, _, _) = pair();
    assert_eq!(
        find_init_array(&Image::new(&a.code)).unwrap()[0],
        0xC000_02A4
    );
    let none = vec![0u8; 4096];
    assert!(find_init_array(&Image::new(&none)).is_err());
    let mut twice = a.code.clone();
    let at = 5000 * 4;
    let head = twice[at..at + 16].to_vec();
    twice[at + 64..at + 80].copy_from_slice(&head);
    assert!(find_init_array(&Image::new(&twice))
        .unwrap_err()
        .contains("2 arrays"));
}

#[test]
fn generate_reports_a_field_that_no_window_can_tell_apart() {
    let (a, _, _) = pair();
    let mut bad = a.layout;
    bad.logger = 0xC000_0000; // the start of the filler: unique, but not where `b` has it
    let b = fixture(37, 2);
    let e = generate(
        (&Image::new(&a.code), &bad),
        &[(&Image::new(&b.code), &b.layout)],
    )
    .unwrap_err();
    assert!(e.contains("logger"), "{e}");
}

#[test]
fn field_names_round_trip_through_get_and_set() {
    let mut l = Layout::V166;
    for (i, n) in FIELD_NAMES.into_iter().enumerate() {
        assert!(l.set(n, 0xC000_0000 + 4 * i as u32), "{n}");
        assert_eq!(l.get(n), Some(0xC000_0000 + 4 * i as u32));
    }
    assert!(!l.set("nope", 1));
    assert_eq!(l.get("nope"), None);
    assert!(Layout::V166.diff(&Layout::V166).is_empty());
}

/// `bank0_CODE.bin` of a real OS from the environment variable `var` (a path), if set.
fn real(var: &str) -> Option<Vec<u8>> {
    std::env::var_os(var).and_then(|p| std::fs::read(p).ok())
}

/// Real images (`NS4_ARM_CODE_166`, `NS4_ARM_CODE_168`: paths of `bank0_CODE.bin`); each test
/// returns early when either is absent.
fn real_pair() -> Option<(Vec<u8>, Vec<u8>)> {
    Some((real("NS4_ARM_CODE_166")?, real("NS4_ARM_CODE_168")?))
}

#[test]
fn real_images_resolve_to_their_reference_tables_by_discovery() {
    for (var, known) in [
        ("NS4_ARM_CODE_166", Layout::V166),
        ("NS4_ARM_CODE_168", Layout::V168),
    ] {
        let Some(code) = real(var) else { continue };
        let r = Layout::resolve(&code).unwrap();
        assert_eq!((r.source, r.layout), (Source::Discovered, known), "{var}");
    }
}

#[test]
fn anchors_made_from_one_real_image_find_the_other_one() {
    let Some((a, b)) = real_pair() else { return };
    for (from, to, want) in [(&a, &b, Layout::V168), (&b, &a, Layout::V166)] {
        let src = if want.version == 168 {
            Layout::V166
        } else {
            Layout::V168
        };
        let t = generate((&Image::new(from), &src), &[]).unwrap();
        let d = discover(&Image::new(to), &t);
        for n in FIELD_NAMES {
            assert_eq!(
                d.get(n),
                want.get(n),
                "{n} of v{}: {:?}",
                want.version,
                d.reason(n)
            );
        }
    }
}

#[test]
fn the_shipped_anchor_table_is_what_the_generator_writes() {
    let Some((a, b)) = real_pair() else { return };
    let t = generate(
        (&Image::new(&a), &Layout::V166),
        &[(&Image::new(&b), &Layout::V168)],
    )
    .unwrap();
    assert_eq!(
        t,
        Anchors::builtin(),
        "regenerate with `arm-layout anchors`"
    );
}

#[test]
fn a_real_image_with_a_changed_function_is_refused_or_survives_by_the_table() {
    let Some((a, _)) = real_pair() else { return };
    // clobber the first words of `logger`: the anchor no longer matches; the image hash changes
    // too, so there is no table fallback and the image is refused with the field named
    let mut code = a;
    let at = (Layout::V166.logger - 0xC000_0000) as usize;
    code[at..at + 4].copy_from_slice(&0xE1A0_0000u32.to_le_bytes());
    let e = Layout::resolve(&code).unwrap_err();
    assert!(
        e.to_string()
            .contains("logger: window of 8 words not found"),
        "{e}"
    );
}
