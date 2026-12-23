"""How often does each census-diff shape occur in the firmware DSP code? (numbers and addresses only)

usage: python census_freq.py IMAGE_DIR [--list]
       python census_freq.py IMAGE_DIR --plus [--list] [--sites OUT_DIR]

`--plus` counts the 88 shapes of the ADSP-21571 census (`plus_census_shapes.txt`, bean ns4-ibvi):
per group the exact shapes (ADI text, immediates as `#`) and the rule class of the group (every
instruction the SHARC+ rule can touch). `--sites OUT_DIR` writes one `<image>_core<N>.txt` per
core with the short-word addresses of all class members, in the format of `NS4_SITE_HITS`.

Same sweep and tiling as `census_diff.py` / `tools/sharc_census.py` (6 core sections of the five
images), but every instruction occurrence is counted, not deduplicated. Each occurrence is labelled
with ADI's `elfdump` text and matched against the shapes the census still reports as differing.
Prints, per shape, the count per image and core (with the short-word address of the first hits when
--list is given). No instruction bytes are printed beyond the mnemonic shape.
"""
import argparse
import collections
import glob
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, '..', '..', '..', 'tools'))

SHAPES = [
    ('stkyx_lw', re.compile(r'^stky[xy]=dm\(.*\(lw\)$')),
    ('mul_dual_swap', re.compile(r'^(if [\w ]+ )?f\d+=f\d+\*f\d+, f\d+=f\d+\+f\d+, f\d+=f\d+-f\d+, r\d+<->s\d+$')),
    ('cond_lshift', re.compile(r'^if [\w ]+ r\d+=lshift r\d+ by ')),
    ('cond_swap', re.compile(r'^if [\w ]+ r\d+<->s\d+$')),
    ('mrf_write_with_move', re.compile(r'^mr[012][fb]=r\d+, (r\d+=dm|dm)\(')),
    ('cond_fpack_move', re.compile(r'^if [\w ]+ r\d+=fpack f\d+, ')),
]


def scan(image_dir):
    """-> {parcels: [(image, core, short_word_address)]} for every tiled occurrence."""
    import ns4_dsp_ldr as ldr
    import sharc_visa as v
    from sharc_census import MIN_HITS, SRAM_CODE_END, SRAM_CODE_START
    occ = collections.defaultdict(list)
    for f in sorted(glob.glob(os.path.join(image_dir, 'dsp_image_*.bin'))):
        img = open(f, 'rb').read()
        blocks, end = ldr.parse_blocks(img)
        if not blocks or end != len(img):
            continue
        image = os.path.basename(f).split('_')[3].split('.')[0]
        for ci, core in enumerate(ldr.split_cores(blocks)):
            mem = bytes(ldr.sram_image(img, core))
            for lo, hi, hits in v.sweep(mem, SRAM_CODE_START, SRAM_CODE_END):
                if hits < MIN_HITS:
                    continue
                insns, _ = v.tile(v.parcels_le(mem[lo:hi]))
                pos = lo // 2
                for _name, parcels in insns:
                    occ[tuple(parcels)].append((image, ci, pos))
                    pos += len(parcels)
    return occ


def classify_all(occ):
    import adi_dis
    order = sorted(occ)
    stream, addr = [], []
    for parcels in order:
        addr.append(len(stream))
        stream += list(parcels)
    listing = adi_dis.disassemble(stream)
    out = {}
    for parcels, a in zip(order, addr):
        entry = listing.get(a)
        if entry and entry[0] == list(parcels):
            out[parcels] = entry[1].strip().lower()
    return out


def count(occ, text):
    res = {k: collections.defaultdict(list) for k, _ in SHAPES}
    for parcels, t in text.items():
        norm = re.sub(r'\s+', ' ', t.replace(' (', '(').replace('( ', '(')).replace('(lw)', ' (lw)').strip()
        norm = norm.replace(' (lw) ', ' (lw)')
        for key, rx in SHAPES:
            if rx.search(norm) or rx.search(t):
                for image, core, pos in occ[parcels]:
                    res[key][(image, core)].append(pos)
    return res


SHAPES_FILE = os.path.join(HERE, 'plus_census_shapes.txt')
GROUP_NAMES = {
    1: 'multiplier + ALU + two memory accesses',
    2: 'float multiply, NaN operands',
    3: 'modify of I7 / I15',
    4: 'MR read in SIMD (harness artefact)',
    5: 'DM(imm, I7) out of table (harness artefact)',
    6: 'shifter immediate (LSHIFT/ASHIFT count, FEXT bit 22)',
    7: 'STKYx/y load (LW or plain)',
}
# Rule class per group: every instruction the SHARC+ rule of the group can reach (never true = artefact).
_MEM2 = re.compile(r'(dm|pm)\(.*\).*(dm|pm)\(')
def _mult_alu_mem2(t):
    """Multiplier + ALU compute with a DM and a PM access (the dual-memory form of group 1)."""
    if not _MEM2.search(t):
        return False
    comps = [c for c in t.split(', ') if 'dm(' not in c and 'pm(' not in c]
    return len(comps) >= 2 and any('*' in c for c in comps)


GROUP_CLASS = {
    1: lambda t: _mult_alu_mem2(t),
    2: lambda t: bool(re.match(r'(if [\w ]+ )?f\d+=f\d+\*f\d+', t)),
    3: lambda t: bool(re.search(r'\bi(7|15)=modify', t)),
    4: lambda t: bool(re.search(r'=mr[012][fb]\b|=mr[fb]\+', t)),
    5: lambda t: False,
    6: lambda t: bool(re.search(r'=(lshift|ashift|fext) \w+ by (0x[0-9a-f]+|-?\d+)', t)),
    7: lambda t: bool(re.match(r'stky[xy]=dm\(', t)),
}


def norm(t):
    return re.sub(r'0x[0-9a-f]+', '#', t.strip())


def load_shapes(path=SHAPES_FILE):
    out = {}
    for line in open(path):
        if line.startswith('#') or not line.strip():
            continue
        g, key = line.rstrip('\n').split('\t', 1)
        out[key] = int(g)
    return out


def plus_report(occ, text, sites_dir=None):
    shapes = load_shapes()
    exact = collections.defaultdict(lambda: collections.defaultdict(list))
    klass = collections.defaultdict(lambda: collections.defaultdict(list))
    for parcels, t in text.items():
        key = norm(t)
        low = t.strip().lower()
        for image, core, pos in occ[parcels]:
            if key in shapes:
                exact[key][(image, core)].append(pos)
            for g, fn in GROUP_CLASS.items():
                if fn(low):
                    klass[g][(image, core)].append(pos)
    cores = sorted({(i, c) for parcels in text for i, c, _ in occ[parcels]})
    print('group | shapes | shapes present | exact occurrences | class occurrences')
    for g in sorted(GROUP_NAMES):
        keys = [k for k, v in shapes.items() if v == g]
        present = [k for k in keys if k in exact]
        ne = sum(len(p) for k in keys for p in exact[k].values())
        nc = sum(len(p) for p in klass[g].values())
        print('%d %s | %d | %d | %d | %d' % (g, GROUP_NAMES[g], len(keys), len(present), ne, nc))
        for img, ci in cores:
            e = sum(len(exact[k].get((img, ci), [])) for k in keys)
            c = len(klass[g].get((img, ci), []))
            if e or c:
                print('    %s core %d: exact %d, class %d' % (img, ci, e, c))
    print('exact shapes present in the firmware:')
    for key in sorted(exact, key=lambda k: (shapes[k], k)):
        per = ', '.join('%s c%d %d' % (i, c, len(p)) for (i, c), p in sorted(exact[key].items()))
        print('  g%d %s: %s' % (shapes[key], key, per))
    if sites_dir:
        os.makedirs(sites_dir, exist_ok=True)
        # local-only map pc -> (group, raw ADI text) for joining with NS4_SITE_HITS output; never commit it
        with open(os.path.join(sites_dir, 'sitemap.tsv'), 'w') as f:
            for parcels, t in text.items():
                low = t.strip().lower()
                gs = [g for g, fn in GROUP_CLASS.items() if fn(low)]
                if norm(t) in shapes or gs:
                    for image, core, pos in occ[parcels]:
                        f.write('%s\t%d\t%X\t%s\t%s\t%s\n' % (image, core, pos, ','.join(map(str, gs)),
                                                               norm(t) if norm(t) in shapes else '', t.strip()))
        for img, ci in cores:
            with open(os.path.join(sites_dir, '%s_core%d.txt' % (img, ci)), 'w') as f:
                for g in sorted(GROUP_NAMES):
                    pcs = sorted(set(klass[g].get((img, ci), [])))
                    ex = sorted({p for k, v in shapes.items() if v == g for p in exact[k].get((img, ci), [])})
                    f.write('%d\tclass\t%s\n' % (g, ','.join('%X' % p for p in pcs)))
                    f.write('%d\texact\t%s\n' % (g, ','.join('%X' % p for p in ex)))
    return exact, klass


# `ASSUMED` forms of bean ns4-llaa (audit rows A14, A15) that a static sweep can see: the source that
# tags them and a pattern on the lower-case `elfdump` text.
ASSUMED = [
    ('bit FIFO (bitfifo.rs)', re.compile(r'bitdep|bitext|bffwrp')),
    ('integer rounding multiply (multiplier.rs)', re.compile(r'\((ssir|suir|usir|uuir)\)')),
    ('plain MR clear (multiplier.rs)', re.compile(r'^(if [\w ]+ )?mr[fb]=0$')),
    ('dual add/subtract (multifunction.rs)', re.compile(r'[rf]\d+=[rf]\d+\+[rf]\d+, ?[rf]\d+=[rf]\d+-[rf]\d+')),
    ('RECIPS/RSQRTS/MANT/LOGB (float_misc.rs)', re.compile(r'recips|rsqrts|mant |logb ')),
    ('SCALB (float_conv.rs)', re.compile(r'scalb')),
    ('FPACK/FUNPACK (shifter_bits.rs)', re.compile(r'fpack|funpack')),
    ('RFRAME/CJUMP (branch_ext.rs)', re.compile(r'rframe|cjump')),
    ('arithmetic DO UNTIL (arith_jump.rs, pcstack.rs)', re.compile(r'do\b.*until(?!.*\blce\b)')),
    ('long-word access (moves.rs)', re.compile(r'\(lw\)')),
    ('MODIFY into another index (dag_modes.rs)', re.compile(r'\bi(\d+)=modify ?\(i(?!\1\b)\d+')),
    ('FADDR/DADDR read (sysregs.rs)', re.compile(r'\b[fd]addr\b')),
    ('LADDR (pcstack.rs)', re.compile(r'\bladdr\b')),
    ('loop and PC stack ops (pcstack.rs)', re.compile(r'(push|pop) (loop|pcstk)|\bpcstk\b')),
    ('timer registers (A15)', re.compile(r'tcount|tperiod|emuclk')),
    ('MODE2 access (A15, TIMEN)', re.compile(r'\bmode2\b')),
]


def assumed_report(occ, text, show):
    print('form | occurrences | per image and core')
    for label, rx in ASSUMED:
        per = collections.defaultdict(list)
        for parcels, t in text.items():
            if rx.search(re.sub(r'\s+', ' ', t.strip().lower())):
                for image, core, pos in occ[parcels]:
                    per[(image, core)].append(pos)
        line = ', '.join('%s c%d %d' % (i, c, len(v)) for (i, c), v in sorted(per.items()))
        print('%s | %d | %s' % (label, sum(map(len, per.values())), line or '-'))
        if show:
            for (i, c), v in sorted(per.items()):
                print('    %s c%d @ %s' % (i, c, ' '.join('%X' % x for x in sorted(v)[:8])))


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('images')
    ap.add_argument('--list', action='store_true')
    ap.add_argument('--plus', action='store_true', help='count the 88 shapes of the ADSP-21571 census')
    ap.add_argument('--assumed', action='store_true', help='count the ASSUMED forms of bean ns4-llaa')
    ap.add_argument('--sites', help='with --plus: directory for the NS4_SITE_HITS lists')
    a = ap.parse_args()
    occ = scan(a.images)
    if a.assumed:
        print('%d instruction occurrences, %d distinct' % (sum(len(v) for v in occ.values()), len(occ)))
        assumed_report(occ, classify_all(occ), a.list)
        return
    if a.plus:
        print('%d instruction occurrences, %d distinct' % (sum(len(v) for v in occ.values()), len(occ)))
        plus_report(occ, classify_all(occ), a.sites)
        return
    total = sum(len(v) for v in occ.values())
    print('%d instruction occurrences, %d distinct' % (total, len(occ)))
    res = count(occ, classify_all(occ))
    for key, _ in SHAPES:
        n = sum(len(v) for v in res[key].values())
        print('%s: %d' % (key, n))
        for (image, core), pos in sorted(res[key].items()):
            line = '  %s core %d: %d' % (image, core, len(pos))
            if a.list:
                line += ' @ ' + ' '.join('%X' % p for p in pos[:8])
            print(line)


if __name__ == '__main__':
    main()
