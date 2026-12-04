"""One command for the ADSP-21573 functional-simulator peripheral probes P1 to P8.

usage: python periph_probe.py [--outdir DIR] [--save]

Generates `periph.asm`/`periph.c` (`gen_periph_probe.py`), builds them with `cc21k -proc ADSP-21573`,
runs them headless through `sim_run.py --target 21573` (about 2 s) and prints every probe word as
`name = value`. `--save` also writes `periph_measured.txt` and `periph_names.json` next to this file.
P7 (SPI2) has no model on this target; it reads back a constant 1 (see the research note). Needs CCES 2.12.1 with an active licence
(`CCES_HOME`), cc21k on PATH or under `CCES_HOME`, and the 32-bit Python 3.6 that `sim_run.py` finds.
"""
import argparse
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import gen_periph_probe  # noqa: E402
import sim_run  # noqa: E402


def cc21k_path():
    """Path of cc21k.exe: PATH first, then the CCES install."""
    exe = os.path.join(sim_run.cces_home(), 'cc21k.exe')
    return exe if os.path.isfile(exe) else 'cc21k'


def build(outdir):
    """Writes the probe sources, builds `periph.dxe` and returns (dxe path, number of output words)."""
    n = gen_periph_probe.build().finish(outdir)
    dxe = os.path.join(outdir, 'periph.dxe')
    cmd = [cc21k_path(), '-proc', 'ADSP-21573', '-si-revision', 'any', '-g', '-O0', '-o', dxe,
           os.path.join(outdir, 'periph.asm'), os.path.join(outdir, 'periph.c')]
    subprocess.check_call(cmd, cwd=outdir, stdout=subprocess.DEVNULL)
    return dxe, n


def run_command(dxe, n, out_file):
    """The `sim_run.py` command line (it re-runs itself under the 32-bit Python 3.6)."""
    return [sys.executable, os.path.join(HERE, 'sim_run.py'), dxe, '--count', str(n), '--exit', '_probe_exit',
            '--target', '21573', '--output', out_file]


def named(names, words):
    """(name, int value) pairs; the last word is the end marker 0xD0E5."""
    return [(a, int(w, 16)) for a, w in zip(names, words)]


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('--outdir')
    ap.add_argument('--save', action='store_true')
    a = ap.parse_args(argv)
    outdir = a.outdir or tempfile.mkdtemp(prefix='ns4-periph-')
    dxe, n = build(outdir)
    out_file = os.path.join(outdir, 'periph_measured.txt')
    subprocess.check_call(run_command(dxe, n, out_file))
    words = open(out_file).read().split()
    if int(words[-1], 16) != 0xD0E5:
        sys.exit('the probe did not reach its end marker')
    names = json.load(open(os.path.join(outdir, 'periph.json')))['names']
    for name, val in named(names, words):
        print('%s = 0x%X' % (name, val))
    if a.save:
        for src, dst in ((out_file, 'periph_measured.txt'), (os.path.join(outdir, 'periph.json'), 'periph_names.json')):
            open(os.path.join(HERE, dst), 'w').write(open(src).read())


if __name__ == '__main__':
    main()
