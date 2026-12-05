//! Context probe of the cycle costs against the simulators (bean `ns4-f8ya` follow-ups).
use super::probe_fixture::{measured, Fixture};
use super::Core;

macro_rules! group {
    ($g:literal) => {
        (
            include_str!(concat!(
                "../../../../docs/research/sharc-seq/ctx_",
                $g,
                "_fixture.txt"
            )),
            include_str!(concat!(
                "../../../../docs/research/sharc-seq/ctx_",
                $g,
                "_measured.txt"
            )),
            include_str!(concat!(
                "../../../../docs/research/sharc-seq/ctx_",
                $g,
                "_names.json"
            )),
        )
    };
}

fn names(json: &str) -> Vec<String> {
    let q: Vec<&str> = json.split('"').skip(1).step_by(2).collect();
    let at = q.iter().position(|n| *n == "names").expect("names key");
    q[at + 1..].iter().map(|s| (*s).to_string()).collect()
}

/// `(case, model, simulator)` for the second (warm) pass, costs off or on.
fn rows(g: (&str, &str, &str), costs: bool) -> Vec<(String, i64, i64)> {
    let mut c = Core::new(&[]);
    c.cycle_costs = costs;
    let got = Fixture::parse(g.0)
        .run(&mut c, 2_000_000)
        .expect("ctx probe ran");
    let want = measured(g.1);
    let n = names(g.2);
    let h = n.len() / 2;
    (0..h)
        .map(|i| (n[i].clone(), i64::from(got[h + i]), i64::from(want[h + i])))
        .collect()
}

/// Simulator minus costs-off model for one case of a group.
fn extra(g: (&str, &str, &str), case: &str) -> i64 {
    let r = rows(g, false);
    let (_, m, s) = r
        .iter()
        .find(|(n, _, _)| n.contains(case))
        .unwrap_or_else(|| panic!("case {case}"));
    s - m
}

/// ADSP-21489 simulator, warm pass, costs off. A loop entry costs one more cycle than the model in
/// every probed context (after ALU, DM read, DAG load, nops; followed by anything), and an inner
/// loop re-entered by an outer loop pays it on every entry.
#[test]
fn loop_entry_plus_one_is_context_independent() {
    let g = group!("ent");
    for case in [
        "n2 b5 plain",
        "n2 b5 after alu",
        "n2 b5 after dm read",
        "n2 b5 after 3 nops",
        "n2 b5 after dag load",
        "n2 b5 followed by alu",
        "n2 b5 followed by dm read",
        "n2 b5 followed by nothing",
        "n2 b5 alu body",
        "n2 b5 dm read body",
        "n4 b4 plain",
        "n4 b4 after alu",
        "n3 b5 plain",
    ] {
        assert_eq!(extra(g, case), 1, "{case}");
    }
    assert_eq!(extra(g, "two loops back to back"), 2);
    let n = group!("nest");
    for k in [1, 2, 3, 4, 6, 8] {
        assert_eq!(
            extra(n, &format!("nest outer {k} inner 2 b5")),
            k,
            "outer {k}"
        );
    }
    assert_eq!(extra(n, "outer 4 inner 2 b5 inner last"), 4);
}

/// Branch costs inside loops and the flag stall (costs off; the table charges the branch part).
#[test]
fn branch_in_loop_and_flag_stall_extras() {
    let g = group!("br");
    for (case, want) in [
        ("loop control (no branch)", 4),
        ("loop call/rts", 6),
        ("loop call (db)/rts (db)", 11),
        ("loop jump forward", 2),
        ("loop jump (db) forward", 7),
        ("straight call/rts", 9),
        ("straight jump", 3),
        ("straight jump (db)", 1),
        ("comp then taken jump", 4),
        ("comp nop then taken jump", 3),
        ("comp nop nop then taken jump", 3),
        ("add then taken jump", 4),
        ("add then not-taken jump", 1),
        ("multiply then taken jump", 5),
        ("comp then cond compute", 0),
        ("comp then cond dm read", 0),
    ] {
        assert_eq!(extra(g, case), want, "{case}");
    }
}

/// A dual read pays the same-block conflict for every probed PM offset up to 0xA000 words from the
/// DM scratch, so the block is at least that large; the model's 64K-word block is consistent.
#[test]
fn dual_read_conflict_holds_up_to_0xa000_words() {
    for (n, m, s) in rows(group!("blk"), false) {
        assert!(s - m >= 5, "{n}: {}", s - m);
    }
}
