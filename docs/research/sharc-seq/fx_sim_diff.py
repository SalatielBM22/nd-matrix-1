"""Effect routines of the DSP images, bit for bit: ADSP-21571 (SHARC+) simulator against the model.

usage: python fx_sim_diff.py IMGDIR fx21.dxe fixture.txt --work DIR --boot-script pno_core1.script
                             --sharc-fx PATH --census-run PATH [--only NAME ..] [--cases N]

IMGDIR holds `FX|PNO/core{1,2}_sram.bin` (`tools/ns4_dsp_ldr.py --sram`). The probe is
`gen_census_probe.py OUT --plus --data-section seg_l1_block1`; its tables must stay clear of the
firmware. Each case loads the image's code, the scenario words (`fx_sim_cases.py`) and the
registers of the FX pass context, calls the routine with `CALL addr (DB)` from the probe slot and
compares the 107 state words, the scratch table and every scenario word. Each case is also run on a
21489-rules core (the rules of the `sharc-fx` oracle) to see whether the SHARC+ rules matter.
Run with a normal Python (numpy not needed); `sim_batch.py` re-executes itself under 32-bit 3.6.
"""
import argparse
import json
import os
import random
import re
import struct
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, '..', '..', '..', 'tools'))
import census_diff as cd  # noqa: E402
import fx_sim_cases as sc  # noqa: E402
from fx_sim_compare import beyond_flags, compare, ulps  # noqa: E402
from fx_sim_reloc import absolute_dm, relocate, relocation, table_addresses, table_relocation  # noqa: E402

# Short words each routine occupies from its entry (to its last `RTS`, with what it calls): only
# these are copied, the rest of the simulator's memory (vector table, C runtime) stays.
LENGTH = {'delay': 0x1FF, 'delay-synth': 0x206, 'delay-ring': 0x25D, 'compressor': 0x80, 'drive': 0x14E,
          'cabinet': 0x100, 'cabinet2': 0x117, 'tremolo': 0xF3, 'tone2': 0xA3, 'tone4': 0xEF, 'lp24': 0x111,
          'leslie': 0xCD3, 'reverb': 0x1E6, 'reverb-piano': 0x22, 'spring': 0x19,
          'apan': 0x8C, 'pump': 0x67, 'chor4': 0x130, 'chor5': 0x135, 'flang': 0xAC, 'phas0': 0x161, 'phas1': 0xD4, 'vibe': 0x130, 'ens': 0x155, 'spin': 0x226, 'rm': 0xAB, 'wah': 0xC9, 'awah': 0xC6}
# Routines outside the entry range that a routine calls through `CALL (M8, I8)`.
CALLEES = {'leslie': [(0x1237F8, 0x117)], 'spring': [(0x123F61, 0x21D)]}
# `reverb`: the core the wrapper calls, at another address in the PNO copy.
COPY_CALLEES = {(name, image): [(core, 0x251)] for name in ('reverb', 'reverb-piano')
                for image, core in (('FX', 0x120D8A), ('PNO', 0x120BAE))}
# Words a routine reads through pointers that its scenario does not set. Unwatched, the simulator
# would keep what an earlier case left there while the model reads zero.
EXTRA_WORDS = {'leslie': [(0x96990, 4), (0xB2F00, 0x100), (0xE3100, 0x500)]}
MODE1 = 0x1E10000             # CBUFEN (set at firmware start-up), PEYEN, BDCST1, BDCST9, RND32
PROBE_DATA = (0xB6B00, 0xB6E00)   # the tables of the `seg_l1_block1` probe (fx21_fixture.txt)
# name -> (scenario key, [(image, core, entry pc)]); FX core 2, FX core 1 and PNO core 1 copies
ROUTINES = {
    'delay': ('delay', [('FX', 2, 0x1206B0), ('FX', 1, 0x1206B0), ('PNO', 1, 0x1204D4)]),
    'delay-synth': ('delay-synth', [('FX', 2, 0x1208AF), ('FX', 1, 0x1208AF), ('PNO', 1, 0x1206D3)]),
    'delay-ring': ('delay-ring', [('FX', 2, 0x120AB5), ('FX', 1, 0x120AB5), ('PNO', 1, 0x1208D9)]),
    'compressor': ('compressor', [('FX', 2, 0x120630), ('FX', 1, 0x120630), ('PNO', 1, 0x120454)]),
    'drive': ('lfo', [('FX', 2, 0x1228CF), ('FX', 1, 0x123243), ('PNO', 1, 0x1235AA)]),
    'cabinet': ('cabinet', [('FX', 2, 0x122A1D), ('FX', 1, 0x123391), ('PNO', 1, 0x1236F8)]),
    'cabinet2': ('cabinet', [('FX', 2, 0x122B1D), ('FX', 1, 0x123491), ('PNO', 1, 0x1237F8)]),
    'tremolo': ('allpass', [('FX', 2, 0x122C39), ('FX', 1, 0x1235AD), ('PNO', 1, 0x123914)]),
    'tone2': ('resonant', [('FX', 2, 0x1243F4), ('FX', 1, 0x124D68), ('PNO', 1, 0x1250CF)]),
    'tone4': ('resonant4', [('FX', 2, 0x124497), ('FX', 1, 0x124E0B), ('PNO', 1, 0x125172)]),
    'lp24': ('lp24', [('FX', 2, 0x124586), ('FX', 1, 0x124EFA), ('PNO', 1, 0x125261)]),
    'leslie': ('leslie', [('PNO', 1, 0x1256AD)]),
    'reverb': ('reverb', [('FX', 2, 0x120FDB), ('FX', 1, 0x120FDB), ('PNO', 1, 0x120DFF)]),
    'reverb-piano': ('reverb-piano', [('FX', 2, 0x1211C1), ('FX', 1, 0x1211C1), ('PNO', 1, 0x120FE5)]),
    'spring': ('spring', [('FX', 2, 0x12435C)]),
    # Mod 1 / Mod 2 effects (the organ and piano units run the PNO core 1 copies)
    'apan': ('apan', [('FX', 2, 0x122D93), ('FX', 1, 0x123707), ('PNO', 1, 0x123A6E)]),
    'pump': ('pump', [('FX', 2, 0x122D2C), ('FX', 1, 0x1236A0), ('PNO', 1, 0x123A07)]),
    'chor4': ('chor4', [('FX', 2, 0x122E24), ('FX', 1, 0x123798), ('PNO', 1, 0x123AFF)]),
    'chor5': ('chor5', [('FX', 2, 0x122F77), ('FX', 1, 0x1238EB), ('PNO', 1, 0x123C52)]),
    'flang': ('flang', [('FX', 2, 0x12348D), ('FX', 1, 0x123E01), ('PNO', 1, 0x124168)]),
    'phas0': ('phas0', [('FX', 2, 0x12379B), ('FX', 1, 0x12410F), ('PNO', 1, 0x124476)]),
    'phas1': ('phas1', [('FX', 2, 0x1238FC), ('FX', 1, 0x124270), ('PNO', 1, 0x1245D7)]),
    'vibe': ('vibe', [('FX', 2, 0x123C84), ('FX', 1, 0x1245F8), ('PNO', 1, 0x12495F)]),
    'ens': ('ens', [('FX', 2, 0x123A7B), ('FX', 1, 0x1243EF), ('PNO', 1, 0x124756)]),
    'spin': ('spin', [('FX', 2, 0x123557), ('FX', 1, 0x123ECB), ('PNO', 1, 0x124232)]),
    'rm': ('rm', [('FX', 2, 0x1239D0), ('FX', 1, 0x124344), ('PNO', 1, 0x1246AB)]),
    'wah': ('wah', [('FX', 2, 0x123DD2), ('FX', 1, 0x124746), ('PNO', 1, 0x124AAD)]),
    'awah': ('awah', [('FX', 2, 0x123E9B), ('FX', 1, 0x12480F), ('PNO', 1, 0x124B76)]),
}
LESLIE_CALLS = (0, 1, 7, 40, 200, 600)
REVERB_TYPES, REVERB_CALLS = (2, 6, 10), (0, 1, 40, 200)


def call_parcels(entry):
    return '06BE04%02X%04X' % (entry >> 16, entry & 0xFFFF) + '00010001'


def runs(words):
    """`{address: word}` as `(start, [words])` runs of consecutive addresses."""
    out = []
    for a in sorted(words):
        if out and out[-1][0] + len(out[-1][1]) == a:
            out[-1][1].append(words[a])
        else:
            out.append((a, [words[a]]))
    return out


def pass_registers(binary, fx2, names):
    """R, S, I, M, L, B of the FX pass context: the first trace row of a call with `BASE_SETS`."""
    from fx_pe import parse_trace

    args = [binary, fx2, '--dev', '0x28300b00=1', '--dev', '0x3108d008=5', '--trigger', '0xC02C2',
            '--stop-at', '0x12139b', '--max', '200000', '--call', '0x1206B0', '--until', '0x1206B2', '--trace']
    for k, v in sc.BASE_SETS.items():
        args += ['--set', '%s=%#x' % (k, v)]
    row = parse_trace(subprocess.check_output(args, universal_newlines=True), 0)[0]
    return {'%s%d' % (p, n): row[p][n] for p in 'rsimlb' for n in range(16)}


def state_of(names, regs, rnd, scr_addr):
    st = cd.make_state(rnd, scr_addr, MODE1)
    for k, v in regs.items():
        st[names.index(k)] = v
    return st


def scenarios(kind, a, rnd, regs_base):
    """List of `(registers, memory, written)` of one routine."""
    import fx_models

    models = dict(fx_models.MODULES)
    if kind == 'leslie':
        sc.BINARY[0] = __import__('pathlib').Path(a.sharc_fx)
        got = sc.leslie_scenarios(os.path.join(a.images, 'PNO', 'core1_sram.bin'), a.boot_script, LESLIE_CALLS)
        return [({'%s%d' % (p, n): row[p][n] for p in 'rsimlb' for n in range(16)}, mem, wr) for row, mem, wr in got]
    if kind in ('reverb', 'reverb-piano'):
        sc.BINARY[0] = __import__('pathlib').Path(a.sharc_fx)
        got = sc.reverb_scenarios(os.path.join(a.images, 'FX', 'core2_sram.bin'), REVERB_TYPES, REVERB_CALLS,
                                  rnd if kind == 'reverb-piano' else None)
        return [({'%s%d' % (p, n): r[p][n] for p in 'rsimlb' for n in range(16)}, mem, wr) for r, mem, wr in got]
    out = []
    if kind == 'spring':
        for k in range(a.cases):
            out.append((sc.spring_registers(regs_base),) + sc.spring_scenario(rnd, k % 2))
        return out
    if kind == 'cabinet':
        import fx_amp_cabinet as amp
        from pathlib import Path

        template = amp.dump(Path(a.sharc_fx), os.path.join(a.images, 'PNO', 'core1_sram.bin'), amp.TEMPLATE_RANGES)
    for _ in range(a.cases):
        regs = dict(regs_base)
        if kind == 'cabinet':
            mem, wr = sc.cabinet_scenario(template, rnd)
            regs['i1'] = amp.CAB_CTX
        elif kind in ('delay-synth', 'delay-ring'):
            mem, wr = sc.delay_variant_scenario(models['delay'].routine(), rnd, kind == 'delay-ring')
        elif kind == 'compressor':
            mem, wr = sc.compressor_scenario(rnd)
        elif kind == 'lp24':
            mem, wr = sc.lp24_scenario(rnd)
        else:
            mem, wr = sc.model_scenario(models[kind].routine(), rnd)
        out.append((regs, mem, wr))
    return out


def case_file(path, image, entry, ranges, cases, names, rnd, scr, scr_addr, plus, extra=()):
    mem = open(image, 'rb').read()
    watch = {w for lo, n in extra for w in range(lo, lo + n)}
    for _, words, written in cases:
        watch |= set(words) | written
    lines = (['plus'] if plus else []) + ['scr ' + ' '.join('%08X' % w for w in scr)]
    for lo, n in ranges:
        code = mem[lo * 2:(lo + n) * 2]
        lines.append('code %x %s' % (lo, ''.join('%04X' % p for p in struct.unpack('<%dH' % n, code))))
    for lo, ws in runs({w: 0 for w in watch}):
        lines.append('watch %x %d' % (lo, len(ws)))
    for lo, ws in runs({w: 0 for w in watch}):
        for first, last in (PROBE_DATA, (sc.PROBE_CODE.start, sc.PROBE_CODE.stop)):
            if lo < last and lo + len(ws) > first:
                raise ValueError('%s: DM words %X..%X lie on the probe' % (path, lo, lo + len(ws)))
    for regs, words, _ in cases:
        st = state_of(names, regs, rnd, scr_addr)
        full = {w: words.get(w, 0) for w in watch}   # every watched word is written: no stale state on the simulator
        chunks = ''.join(' | %x %s' % (lo, ' '.join('%08X' % w for w in ws)) for lo, ws in runs(full))
        lines.append(call_parcels(entry) + ' ' + ' '.join('%08X' % w for w in st) + chunks)
    open(path, 'w').write('\n'.join(lines) + '\n')
    return [w for lo, ws in runs({w: 0 for w in watch}) for w in range(lo, lo + len(ws))]


def lines_of(path):
    return open(path).read().count('\n') if os.path.exists(path) else 0


def run_simulator(command, output, stall=480.0, poll=5.0):
    """Runs `sim_batch.py` to the end. After enough calls the cycle-accurate simulator can stop
    answering in a case that passes on its own, and its `Halt` does not end it: when `output` gets no
    new line for `stall` seconds (the start-up takes about 140 s, over 200 s with six sessions at once), the process is killed and
    restarted with `--resume`. A case that stalls twice in a row is a real failure."""
    resume, last_stall = [], None
    while True:
        child = subprocess.Popen(command + resume)
        count, since = lines_of(output) if resume else 0, time.time()
        while child.poll() is None:
            time.sleep(poll)
            now = lines_of(output)
            if now != count:
                count, since = now, time.time()
            elif time.time() - since > stall:
                subprocess.call(['taskkill', '/T', '/F', '/PID', str(child.pid)])
                child.wait()
                break
        else:
            if child.returncode:
                raise subprocess.CalledProcessError(child.returncode, command)
            return
        done = lines_of(output)
        if done == last_stall:
            raise RuntimeError('case %d does not return in a fresh simulator' % done)
        print('simulator stalled at case %d, restarting' % done, file=sys.stderr, flush=True)
        resume, last_stall = ['--resume'], done


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('images')
    ap.add_argument('dxe')
    ap.add_argument('fixture')
    ap.add_argument('--work', required=True)
    ap.add_argument('--boot-script', required=True, help='pno_core1.script of tools/arm_bulk_tables.py capture')
    ap.add_argument('--sharc-fx', required=True)
    ap.add_argument('--census-run', required=True)
    ap.add_argument('--only', nargs='*', default=None)
    ap.add_argument('--cases', type=int, default=24)
    ap.add_argument('--seed', type=int, default=1)
    ap.add_argument('--resume', action='store_true', help='keep the finished cases of sim.txt')
    ap.add_argument('--skip-sim', action='store_true', help='reuse sim.txt of --work')
    a = ap.parse_args()
    a.sharc_fx, a.census_run = os.path.abspath(a.sharc_fx), os.path.abspath(a.census_run)
    os.makedirs(a.work, exist_ok=True)
    names = cd.layout()
    n_state = cd.gen.N_STATE
    syms = {l.split()[1]: int(l.split()[2], 16) for l in open(a.fixture) if l.startswith('sym ')}
    regs_base = pass_registers(a.sharc_fx, os.path.join(a.images, 'FX', 'core2_sram.bin'), names)
    jobs = []   # (label, plus file, 21489 file, watched addresses, cases)
    for name, (kind, copies) in ROUTINES.items():
        if a.only and name not in a.only:
            continue
        made = scenarios(kind, a, random.Random(a.seed), regs_base)
        def operands(image, core, entry):
            path = os.path.join(a.images, image, 'core%d_sram.bin' % core)
            spans = [(entry, LENGTH[name])] + COPY_CALLEES.get((name, image), [])
            return [x for lo, n in spans for x in absolute_dm(path, lo, n)]

        def tables(image, core, entry):
            path = os.path.join(a.images, image, 'core%d_sram.bin' % core)
            return table_addresses(path, entry, LENGTH[name])

        base, base_tables = operands(*copies[0]), tables(*copies[0])
        for image, core, entry in copies:
            label = '%s_%s%d_%x' % (name, image, core, entry)
            img = os.path.join(a.images, image, 'core%d_sram.bin' % core)
            files, watched = [], None
            moves = relocation(base, operands(image, core, entry))
            tabled = table_relocation(base_tables, tables(image, core, entry))
            placed = relocate(made, {**tabled, **moves})
            for plus, tag in ((True, 'plus'), (False, 'adsp21489')):
                rnd = random.Random(a.seed + 1)
                scr = [rnd.getrandbits(32) for _ in range(cd.SCR_WORDS)]
                path = os.path.join(a.work, '%s_%s.txt' % (label, tag))
                ranges = [(entry, LENGTH[name] + 2)] + CALLEES.get(name, []) + COPY_CALLEES.get((name, image), [])
                watched = case_file(path, img, entry, ranges, placed, names, rnd, scr, syms['_scr'], plus,
                                    EXTRA_WORDS.get(name, []))
                files.append(path)
            jobs.append((label, files[0], files[1], watched, len(made), moves))
    sim_path = os.path.join(a.work, 'sim.txt')
    if not a.skip_sim:
        if os.path.exists(sim_path) and not a.resume:
            os.remove(sim_path)
        run_simulator([sys.executable, os.path.join(HERE, 'sim_batch.py'), a.dxe] + [j[1] for j in jobs]
                      + ['--output', sim_path, '--target', '21571', '--case-timeout', '100000']
                      + (['--resume'] if a.resume else []), sim_path)
    sim = open(sim_path).read().split('\n')
    pos, report = 0, []
    for label, plus_file, old_file, watched, n, moves in jobs:
        s = sim[pos:pos + n]
        pos += n
        done = sum(1 for l in s if l and not l.startswith(('HALT', 'FAULT')))
        row = {'routine': label, 'cases': n, 'watched_words': len(watched),
               'moved': {'%x' % k: '%x' % v for k, v in moves.items()}}
        for tag, path in (('plus', plus_file), ('adsp21489', old_file)):
            model = subprocess.check_output([a.census_run, a.fixture, path], universal_newlines=True).split('\n')[:n]
            bad = compare(s, model, names, n_state, watched)
            row[tag] = len(bad)
            if tag == 'adsp21489':
                bad = beyond_flags(bad)
                row['adsp21489_beyond_flags'] = len(bad)
            if bad:
                i, d = bad[0]
                row[tag + '_first'] = {'case': i, 'words': len(d), 'sample': d[:8]}
                row[tag + '_max_float_diff'] = max(ulps(x) for _, x in bad)
        row['sim_failed'] = n - done   # a case without a simulator line is not a match
        report.append(row)
        print(json.dumps(row), flush=True)
    open(os.path.join(a.work, 'report.json'), 'w').write(json.dumps(report, indent=1) + '\n')


if __name__ == '__main__':
    main()
