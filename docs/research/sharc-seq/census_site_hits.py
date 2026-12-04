"""Joins the site lists of `census_freq.py --plus --sites DIR` with `NS4_SITE_HITS` output (bean ns4-ibvi).

usage: python census_site_hits.py SITES_DIR CORE=HITFILE... [--exact-shapes FREQ_OUT]

CORE is `IMAGE_coreN` as written by `--sites` (N = 0 for core 1, 1 for core 2). HITFILE is the stderr of a
run that had `NS4_SITE_HITS` set (`site_hits pc=0x.. count=N`); several files for one CORE are merged
by taking the largest count per site. Prints, per core and group: sites in the rule class, sites that ran,
total executions, and the same for the exact shapes of the 88. Counts and addresses only.
"""
import collections
import re
import sys

GROUPS = range(1, 8)


def read_hits(paths):
    hits = collections.defaultdict(int)
    for p in paths:
        for line in open(p):
            m = re.match(r'site_hits pc=0x([0-9a-f]+) count=(\d+)', line)
            if m:
                pc = int(m.group(1), 16)
                hits[pc] = max(hits[pc], int(m.group(2)))
    return hits


def read_sites(path):
    out = {}
    for line in open(path):
        g, kind, v = line.rstrip('\n').split('\t')
        out[(int(g), kind)] = [int(x, 16) for x in v.split(',') if x]
    return out


def summarize(sites, hits):
    rows = []
    for g in GROUPS:
        row = [g]
        for kind in ('exact', 'class'):
            pcs = sites.get((g, kind), [])
            ran = [p for p in pcs if hits.get(p)]
            row += [len(pcs), len(ran), sum(hits[p] for p in ran)]
        rows.append(row)
    return rows


def shapes_table(sites_dir, runs):
    """Per exact shape and core: sites, sites that ran, executions (needs the local sitemap.tsv)."""
    rows = collections.defaultdict(lambda: collections.defaultdict(lambda: [0, 0, 0]))
    shift_imm = collections.defaultdict(lambda: [0, 0, 0])   # core -> [immediate shift sites, sites the rule changes, of those that ran]
    hits = {c: read_hits(p) for c, p in runs.items()}
    for line in open('%s/sitemap.tsv' % sites_dir):
        image, ci, pc, groups, key, text = line.rstrip(chr(10)).split(chr(9), 5)
        core = '%s_core%d' % (image, int(ci))
        pc = int(pc, 16)
        n = hits.get(core, {}).get(pc, 0)
        if key:
            r = rows[key][core]
            r[0] += 1
            r[1] += 1 if n else 0
            r[2] += n
        m = re.search(r'=(lshift|ashift) \w+ by (0x[0-9a-f]+|-?\d+)$', text.strip().lower())
        if m:
            v = int(m.group(2), 0) & 0xFFF
            lo = v & 0xFF
            st = shift_imm[core]
            st[0] += 1
            if 0 < lo < 0x80 and v >> 8:   # positive low byte with bits 8..11 set: SHARC+ shifts by 32 or more
                st[1] += 1
                st[2] += 1 if n else 0
    return rows, shift_imm


def main():
    sites_dir = sys.argv[1]
    runs = collections.defaultdict(list)
    for a in sys.argv[2:]:
        core, path = a.split('=', 1)
        runs[core].append(path)
    for core in sorted(runs):
        sites = read_sites('%s/%s.txt' % (sites_dir, core))
        hits = read_hits(runs[core])
        print(core, 'sites with a count:', len(hits))
        print('group | exact sites | exact ran | exact execs | class sites | class ran | class execs')
        for r in summarize(sites, hits):
            print(' | '.join(str(x) for x in r))
    import os
    if os.path.exists('%s/sitemap.tsv' % sites_dir):
        rows, shift_imm = shapes_table(sites_dir, {c: runs[c] for c in runs})
        print('exact shapes: shape | core: sites/ran/execs')
        for key in sorted(rows):
            print(key, '|', '; '.join('%s: %d/%d/%d' % (c, *v) for c, v in sorted(rows[key].items())))
        print('LSHIFT/ASHIFT immediates per core [all, changed by the SHARC+ rule, of those that ran]:', dict(shift_imm))


if __name__ == '__main__':
    main()
