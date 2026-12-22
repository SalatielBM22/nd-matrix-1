# Organ footage weights from a compile-time table (issue #691)

- **Checked:** 2026-12-21, `main` @ `cac8472`, 4 vCPU Intel Xeon x86_64 container, release build.
- **Sources:** `valgrind --tool=callgrind` on `ns4 bench --scenario worst --blocks 400`; `crates/nord-core/src/organ/{b3_keys,b3_weights}.rs`.
- **Question:** `key_footage_weights` had about 5 % self time in `worst`. Why does a key-down table lookup run per frame?

The percussion partial of `OrganLayer::sum_b3_weights` asks for the 4' weight of every held key on every frame. The function searched the 24 captured keys and interpolated each time, although it depends on the key only.

It now reads a 128-entry table built at compile time by the same rule. A test evaluates the old run-time rule for keys -60..199 and compares bits.

| `--blocks 400` | instructions before | after |
|---|---|---|
| worst (88 keys, two organ layers) | 24.06 G | 22.80 G (-5.3 %) |
| typical | 12.04 G | 11.98 G (-0.6 %) |
| idle | 13.02 G | 13.02 G (no held keys) |

Hashes of `worst`, `typical`, `idle`, `organ-bass` and `organ-farfisa` equal a build of `main`.

## Implications

The gain scales with held keys while percussion sounds. It does nothing for an idle engine.

## Follow-ups

- The same percussion loop still scans all 128 held flags per frame.
