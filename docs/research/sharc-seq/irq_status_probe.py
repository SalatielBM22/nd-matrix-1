"""Which interrupt entries of the ADSP-21571 push the status stack (`vectors.rs`, bean ns4-llaa).

usage: python irq_status_probe.py cens21.dxe --work DIR --easm PATH --elfdump PATH [--vector NAME]
       [--mode1 HEX] [--astat HEX]

`PCSTK` is printed too (its bits 31:24 at an interrupt entry); `--mode1` and `--astat` set the
state the interrupt is latched in.

The census probe loads a core state, then the slot unmasks one interrupt, enables `IRPTEN` and
latches it by writing `IRPTL` (nothing is written to the vector table). The instructions are
single-stepped and the debugger reads `PC` and `STKY`: `STKY` bit 24 (`SSEM`, status stack empty)
is clear after an entry that pushed the status stack. One simulator session per vector (about
4 minutes of start-up each); a session that prints nothing for minutes is hung: stop it and its
`sharcxi-cas-server.dll` child.
"""
import argparse
import os
import random
import struct
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, '..', '..', '..', 'tools'))
import sim_batch as sb  # noqa: E402
import sim_run  # noqa: E402

# IRPTL bit = vector number. Only these latch from software; a `bit set irptl` of PARI, ILOPI,
# CB7I, SOVFI, BKPI, SECI, CB15I or FIXI does not (the PC lands on the emulator vector instead).
VECTORS = {'TMZHI': 11, 'TMZLI': 22, 'SFT0I': 28, 'SFT1I': 29, 'SFT2I': 30, 'SFT3I': 31}
IVT = 0x90000                                       # 48-bit address, 4 words per vector
SSEM = 1 << 24


def instructions(bit):
    mask = 1 << bit
    return 'bit set imask %#x; bit set mode1 0x1000; bit set irptl %#x;' % (mask, mask)


def write_case(a, path, vector):
    import census_diff as cd  # needs a current Python, unlike the stepping half
    from simd_sysreg_probe import assemble
    names = cd.layout()
    code = assemble([instructions(VECTORS[vector])], a.work, a.easm, a.elfdump)[0]
    assert len(code) == 40, 'longer than the slot: %s' % code
    rnd = random.Random(7)
    scr = [rnd.getrandbits(32) for _ in range(cd.SCR_WORDS)]
    state = cd.make_state(rnd, sim_run.elf_symbols(os.path.abspath(a.dxe))['_scr'], 0)
    state[names.index('mode1')] = a.mode1
    if a.astat is not None:
        state[names.index('astat')] = state[names.index('astaty')] = a.astat
    with open(path, 'w') as f:
        f.write('scr %s\n%s %s\n' % (' '.join('%08X' % w for w in scr), code, ' '.join('%08X' % w for w in state)))


def step(dxe, casefile, vector):
    """Runs under 32-bit Python 3.6."""
    home = sim_run.cces_home()
    sys.path.insert(0, sim_run.unpack_wheel())
    os.environ['PATH'] = os.path.join(home, 'System') + os.pathsep + os.environ['PATH']
    os.environ.setdefault('CCES_HOME', home)
    import TpsdkServer.TpsdkServer as T
    syms = sim_run.elf_symbols(dxe)
    scr, _, cases = sb.read_cases(casefile)
    T.Connect(*sim_run.TARGET_PLUS)
    try:
        T.LoadProgram(0, dxe, False)
        T.RemoveAllBreakpoints(0)
        T.SetBreakpointAtAddress(0, syms['_probe_exit'])
        T.Run(0, True)
        for name in ('STKYx', 'STKYX', 'STKY'):   # the debugger's spelling differs between targets
            try:
                info = T.GetRegisterInfoByName(0, ['PC', name, 'PCSTK'])
                break
            except RuntimeError as error:
                print(error)
        else:
            sys.exit('no STKY register name is known to this simulator')

        def read(i):
            buf = bytearray((i.BitSize + 7) // 8)
            T.GetRegister(0, i.RegId, buf)
            return int(''.join('%02X' % b for b in buf), 16)

        T.SetBreakpointAtAddress(0, syms['_slot'])
        parcels, state = cases[0][0], cases[0][1]
        ps = [int(parcels[i:i + 4], 16) for i in range(0, len(parcels), 4)]
        T.SetMemory(0, 5, syms['_st'], len(state), 1, bytearray(sb.words_bytes(state)))
        T.SetMemory(0, 5, syms['_scr'], sb.SCR_WORDS, 1, bytearray(sb.words_bytes(scr)))
        T.SetMemory(0, 17, syms['_slot'], len(ps), 1, bytearray(struct.pack('>%dH' % len(ps), *ps)))
        T.Run(0, True)
        if read(info[0]) != syms['_slot']:
            T.Run(0, True)
        before = read(info[1])
        print('%s slot: PC=%06X STKY=%08X' % (vector, read(info[0]), before))
        for n in range(8):
            T.StepAsm(0, True)
            pc, stky = read(info[0]), read(info[1])
            print('step %d PC=%06X STKY=%08X status_stack=%s PCSTK=%08X'
                  % (n, pc, stky, 'empty' if stky & SSEM else 'pushed', read(info[2])))
            sys.stdout.flush()
            if pc == IVT + 4 * VECTORS[vector]:
                break
    finally:
        T.Disconnect()


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('dxe')
    for flag in ('--work', '--easm', '--elfdump'):
        ap.add_argument(flag)
    ap.add_argument('--vector', choices=sorted(VECTORS), help='run only this vector')
    ap.add_argument('--mode1', type=lambda t: int(t, 16), default=0, help='MODE1 when the interrupt is latched')
    ap.add_argument('--astat', type=lambda t: int(t, 16), help='ASTATx and ASTATy when it is latched')
    ap.add_argument('--step', help='(internal) case file to step under 32-bit Python')
    a = ap.parse_args()
    dxe = os.path.abspath(a.dxe)
    if a.step:
        step(dxe, a.step, a.vector)
        return
    if not (a.work and a.easm and a.elfdump):
        ap.error('--work, --easm and --elfdump are required')
    os.makedirs(a.work, exist_ok=True)
    py = sim_run.find_python()
    if not py:
        sys.exit('need 32-bit Python 3.6 (see sim_run.py)')
    for vector in [a.vector] if a.vector else VECTORS:
        path = os.path.join(os.path.abspath(a.work), vector + '.txt')
        write_case(a, path, vector)
        sys.stdout.flush()
        subprocess.check_call([py, '-u', os.path.abspath(__file__), dxe, '--vector', vector, '--step', path])


if __name__ == '__main__':
    main()
