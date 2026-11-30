"""Selects the committed replay sample `plus_probe_cases.txt` / `plus_probe_measured.txt` from the two
ADSP-21571 probe runs of docs/research/sharc-plus-census.md.

usage: python plus_probe_select.py WORK1 WORK2 OUTDIR [--cases-only]
  WORK1 / WORK2: work directories of `plus_probe_gen1.py` / `plus_probe_gen2.py` (cases.txt, meta.json) after
  `sim_batch.py ... --target 21571` (sim.txt). `--cases-only` writes only the cases file, which is
  reproducible without CCES.

The sample is 719 of the 3,264 probe cases (1,820 + 1,444), kept small for the regression replay
(`crates/nord-sharc/src/core/census_regress.rs`). Rule per group (group = first field of `meta.json`):

| group | kept | rule |
|---|---|---|
| nan (344) | 118 | every third case (index % 3 == 0) plus indices 175, 247 (x positive NaN, y negative NaN) and 338 (first `f10=f5*f10` case) |
| mod (298) | 149 | every second case, starting with the first |
| shift (1,082, gen1) | 0 | superseded by gen2 shiftA..C |
| modmem, lw, mrtwin | all (12, 64, 12) | |
| addr (8) | 4 | the four in-table cases (the others are the harness artefact of `census_diff.out_of_table`) |
| shiftA (704) | 220 | high nibbles 0, 1, 2, 8, 15 of the 12-bit count, both ops, all low bytes, both R12 values |
| shiftB (320) | 40 | word bits 26..22 in {0, 1, 22, 23} |
| shiftC (420) | 100 | every fourth case (index % 4 == 0) except the 20 known-open FEXT/FDEP/OR FDEP cases with length 0 and position 60 or 63 (simulator sets SZ, model does not; outside the firmware) |

`measured` keeps, per case, the 107 state words and the scratch words that changed (`core::census::compact`).
"""
import json
import os
import re
import sys

N_STATE = 107


def keep(group, i, label):
    """True when case `i` (index inside its group) of `group` belongs to the sample."""
    if group == 'nan':
        return i % 3 == 0 or i in (175, 247, 338)
    if group == 'mod':
        return i % 2 == 0
    if group == 'shift':
        return False   # gen1 shift sweep (1,082 cases): superseded by gen2 shiftA..C
    if group in ('modmem', 'lw', 'mrtwin'):
        return True
    if group == 'addr':
        return 'in range' in label
    if group == 'shiftA':
        data = int(re.search(r'data=([0-9A-F]+)', label).group(1), 16)
        return data >> 8 in (0, 1, 2, 8, 15)
    if group == 'shiftB':
        return int(label.rsplit('extra=', 1)[1], 16) in (0, 1, 22, 23)
    if group == 'shiftC':
        m = re.search(r'len=(\d+) pos=(\d+)', label)
        known_open = m.group(1) == '0' and m.group(2) in ('60', '63')
        return i % 4 == 0 and not known_open
    raise ValueError(group)


def compact(line, scr):
    w = line.split()
    out = w[:N_STATE]
    for i, x in enumerate(w[N_STATE:]):
        if int(x, 16) != scr[i]:
            out.append('@%d=%s' % (i, x))
    return ' '.join(out)


def select(work):
    """Returns (scr line, [(case line, sim line or None)]) of the sample of one probe run."""
    meta = json.load(open(os.path.join(work, 'meta.json')))
    lines = open(os.path.join(work, 'cases.txt')).read().split('\n')
    scr_line = lines[1]
    cases = [l for l in lines if l and not l.startswith(('plus', 'scr'))]
    sim_path = os.path.join(work, 'sim.txt')
    sim = open(sim_path).read().split('\n') if os.path.exists(sim_path) else None
    seen = {}
    out = []
    for k, ((group, label, _), case) in enumerate(zip(meta, cases)):
        i = seen.get(group, 0)
        seen[group] = i + 1
        if keep(group, i, label):
            out.append((case, sim[k] if sim else None))
    return scr_line, out


def main(argv):
    cases_only = '--cases-only' in argv
    work1, work2, outdir = [a for a in argv[1:] if not a.startswith('--')]
    scr_line, a = select(work1)
    scr2_line, b = select(work2)
    # the cases file keeps the first run's scratch table; each run's results are compacted against the
    # table that run's simulator started with (the second run's own, seed 215712)
    rows = [(c, s, scr_line) for c, s in a] + [(c, s, scr2_line) for c, s in b]
    with open(os.path.join(outdir, 'plus_probe_cases.txt'), 'w') as f:
        f.write('plus\n' + scr_line + '\n')
        for case, _, _ in rows:
            f.write(case + '\n')
    if not cases_only:
        with open(os.path.join(outdir, 'plus_probe_measured.txt'), 'w') as f:
            for _, sim, table in rows:
                f.write(compact(sim, [int(x, 16) for x in table.split()[1:]]) + '\n')
    print(len(rows), 'cases')


if __name__ == '__main__':
    main(sys.argv)
