"""Does a `SECI` entry push the status stack, and what does `PCSTK` hold there (`vectors.rs`).

usage: python seci_push_probe.py --work DIR

A small core program on the ADSP-21573 functional simulator (the only target that models SEC0)
either raises SEC source 69 or latches `SFT0I` (the control, measured on the 21571 too). The
debugger single-steps from `probe_go` to the vector and reads `PC`, `STKY` (bit 24 `SSEM`: status
stack empty), `PCSTK`, `MODE1` and `IRPTL`. Sibling-chip model: the results are EMPIRICAL.
Needs CCES 2.12.1 and the 32-bit Python 3.6 of `sim_run.py`; a few seconds per source.
"""
import argparse
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import gen_periph_probe as gp  # noqa: E402
import sim_run  # noqa: E402

SOURCES = {'SECI': 15, 'SFT0I': 28}                  # IRPTL bit = vector number
IVT = 0x90000
SSEM = 1 << 24
REGISTERS = ('PC', 'STKY', 'PCSTK', 'MODE1', 'IRPTL')
STKY_NAMES = ('STKY', 'STKYx', 'STKYX')            # the debugger's spelling differs between targets


def program(source):
    """The assembly of one case: set up, stop at `probe_go`, then raise the interrupt."""
    g = gp.Gen()
    g.asm = [line for line in g.asm if not line.startswith(('.section/dm', '.global _out', '.var _out'))]
    g.asm[g.asm.index('.global probe.;'):g.asm.index('.global probe.;')] = ['.global probe_go;']
    mask = 1 << SOURCES[source]
    if source == 'SECI':
        g.wr(gp.SEC, 1)
        g.wr(gp.SEC + 0x440, 1)
        g.wr(gp.SEC + 0xA28, 0x01000005)
        g.emit('r0 = 69;')
        fire = 'dm(0x%X) = r0;' % (gp.SEC + 0x8)
    else:
        fire = 'bit set irptl 0x%X;' % mask
    g.emit('bit set imask 0x%X;' % mask, 'bit set mode1 0x1000;')
    g.asm.append('probe_go:')
    g.emit(fire, *['nop;'] * 32)
    g.asm += ['_probe_exit:', '    nop;', '    leaf_exit;', '.probe..end:']
    return '\n'.join(g.asm) + '\n'


def build(work, source):
    base = os.path.join(work, source.lower())
    with open(base + '.asm', 'w') as f:
        f.write(program(source))
    with open(base + '.c', 'w') as f:
        f.write('extern void probe(void);\nint main(void) { probe(); return 0; }\n')
    cc = os.path.join(sim_run.cces_home(), 'cc21k.exe')
    subprocess.check_call([cc, '-proc', 'ADSP-21573', '-si-revision', 'any', '-g', '-O0', '-o', base + '.dxe',
                           base + '.asm', base + '.c'], cwd=work, stdout=subprocess.DEVNULL)
    return base + '.dxe'


def step(dxe, source):
    """Runs under 32-bit Python 3.6."""
    home = sim_run.cces_home()
    sys.path.insert(0, sim_run.unpack_wheel())
    os.environ['PATH'] = os.path.join(home, 'System') + os.pathsep + os.environ['PATH']
    os.environ.setdefault('CCES_HOME', home)
    import TpsdkServer.TpsdkServer as T
    syms = sim_run.elf_symbols(dxe)
    T.Connect(*sim_run.TARGET_21573)
    try:
        T.LoadProgram(0, dxe, False)
        T.RemoveAllBreakpoints(0)
        T.SetBreakpointAtAddress(0, syms['probe_go'])
        T.Run(0, True)
        info = []
        for name in REGISTERS:
            for spelling in (STKY_NAMES if name == 'STKY' else (name,)):
                try:
                    info.append(T.GetRegisterInfoByName(0, [spelling])[0])
                    break
                except RuntimeError as error:
                    print(error)
            else:
                sys.exit('unknown register %s' % name)

        def read():
            out = []
            for i in info:
                buf = bytearray((i.BitSize + 7) // 8)
                T.GetRegister(0, i.RegId, buf)
                out.append(int(''.join('%02X' % b for b in buf), 16))
            return out

        def show(tag, v):
            print('%s %-6s PC=%06X STKY=%08X status_stack=%s PCSTK=%X MODE1=%08X IRPTL=%08X'
                  % (source, tag, v[0], v[1], 'empty' if v[1] & SSEM else 'pushed', v[2], v[3], v[4]))

        show('before', read())
        for n in range(40):
            T.StepAsm(0, True)
            v = read()
            if v[0] == IVT + 4 * SOURCES[source]:
                show('entry', v)
                for after in range(1, 4):            # in case the flags settle after the entry
                    T.StepAsm(0, True)
                    show('+%d' % after, read())
                break
        else:
            show('never', read())
    finally:
        T.Disconnect()


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('--work', required=True)
    ap.add_argument('--step', nargs=2, help='(internal) dxe and source to step under 32-bit Python')
    a = ap.parse_args()
    if a.step:
        step(*a.step)
        return
    work = os.path.abspath(a.work)
    os.makedirs(work, exist_ok=True)
    py = sim_run.find_python()
    if not py:
        sys.exit('need 32-bit Python 3.6 (see sim_run.py)')
    for source in SOURCES:
        dxe = build(work, source)
        sys.stdout.flush()
        subprocess.check_call([py, '-u', os.path.abspath(__file__), '--work', work, '--step', dxe, source])


if __name__ == '__main__':
    main()
