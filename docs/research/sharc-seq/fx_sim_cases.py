"""Inputs of the effect routines that `fx_sim_diff.py` runs on the simulator and on the model.

A scenario is `{address: word}` with every DM word the routine reads or writes; the registers come
from the FX pass context of `sharc-fx --trace` (`tools/fx_oracle.py`). The words are synthetic
(the generators of the Python models) except the Leslie, which uses the boot log and the state the
Python model (word for word with the oracle) has reached after some calls, and the cabinet, which
uses the template words of the PNO image with random taps.
"""
import random
import struct
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / 'tools'))

IN_ADDR, CTX = 0xB1000, 0xB2040
BASE_SETS = {'I0': IN_ADDR, 'I1': CTX, 'M0': 0, 'M2': 2, 'M9': 1}


def bits(x):
    return struct.unpack('<I', struct.pack('<f', x))[0]


def model_scenario(rt, rng):
    """`(memory, written addresses)` of one scenario of a Python model routine (`fx_oracle.Routine`)."""
    import fx_oracle as fo

    case = rt.scenario(rng)
    _, written = fo.model_run(rt, case)
    return {**rt.static, **case}, set(written)


RING, RING_LEN = 0xB5400, 0x100


def delay_variant_scenario(rt, rng, ring):
    """The delay scenario with the words `0x1208AF` and `0x120AB5` also read: a second frame of
    input and output, and for the ring variant its packed delay line (base, write pointer and
    length in the context) and the two filter words it keeps at `0xC02CC..CF`. The variants have
    no Python model, so the context is synthetic: a comparison input, not a firmware state."""
    import fx_oracle as fo

    case = rt.scenario(rng)
    mem = {**rt.static, **case}
    _, written = fo.model_run(rt, case)
    mem.update({a + k: bits(rng.uniform(-0.8, 0.8)) for a in (IN_ADDR, IN_ADDR + 0x2000) for k in range(4, 8)})
    mem.setdefault(CTX + 0x26, bits(rng.uniform(0.05, 1.0)))
    if ring:
        pack = lambda: (rng.randrange(0x3000, 0x4000) << 16) | rng.randrange(0x3000, 0x4000)
        mem.update({RING + k: pack() for k in range(RING_LEN + 8)})
        mem.update({0xC02CC + k: bits(rng.uniform(-0.5, 0.5)) for k in range(4)})
        mem[CTX + 0x14] = rng.randrange(2)
        mem[CTX + 0x1A] = RING
        mem[CTX + 0x1B] = RING + rng.randrange(RING_LEN)
        mem[CTX + 0x21] = RING_LEN
    return mem, set(written)


def compressor_scenario(rng):
    """Compressor `0x120630`: random floats in the context window, two stereo frames of audio."""
    mem = {CTX + o: bits(rng.uniform(0.0, 1.0)) for o in range(-0x20, 0x20)}
    mem.update({IN_ADDR + k: bits(rng.uniform(-0.8, 0.8)) for k in range(8)})
    return mem, set()


def lp24_scenario(rng):
    import fx_model_lp24 as m

    case = m.random_case(rng.randrange(1 << 30), rng.randrange(2))
    return dict(case['mem']), set()


def cabinet_scenario(template, rng):
    """Cabinet `0x122A1D` / `0x122B1D`: the template words of the PNO image (pointers, counts), random
    FIR taps at PM `0x96980..` and random audio."""
    mem = dict(template)
    for a in range(0x96980, 0x96A80):
        mem[a] = bits(rng.uniform(-0.1, 0.1))
    mem.update({IN_ADDR + k: bits(rng.uniform(-0.8, 0.8)) for k in range(8)})
    return mem, set()


def recording(base):
    """`base` memory class that keeps, per call, the value each touched word had before the call."""

    class Recording(base):
        def __getitem__(self, a):
            v = super().__getitem__(a)
            self.seen.setdefault(a, v)
            return v

        def __setitem__(self, a, v):
            if a not in self.seen:
                try:
                    self.seen[a] = super().__getitem__(a)
                except KeyError:
                    self.seen[a] = 0
            self.written.add(a)
            super().__setitem__(a, v)

        def start_call(self):
            self.seen, self.written = {}, set()

    return Recording


def leslie_scenarios(pno1, script, calls):
    """One scenario per wanted call index: registers of that call and the memory words it touches,
    as they are before the call (the model runs every earlier call)."""
    import fx_leslie_check as lc
    import fx_leslie_ops as ops
    from fx_pe import parse_traces, wd
    import fx_model_leslie as model

    wanted = sorted(calls)
    traces = parse_traces(lc.oracle(Path(pno1), Path(script), wanted[-1] + 1, BINARY[0]))
    overlay = lc.lr_boot(Path(script))
    overlay.update(lc.rotor_words())

    mem = recording(ops.LazyMem)(Path(pno1).read_bytes(), overlay)
    mem.start_call()
    inputs = lc.input_words(wanted[-1] + 1)
    out = []
    for k in range(wanted[-1] + 1):
        rows = traces[k]
        for j, w in enumerate(inputs[k]):
            mem[lc.lr.IO + j] = w
        mem.start_call()
        m = lc.entry_machine(rows[0], mem, rows)
        m.callees[0x1237F8] = model.callee
        try:
            model.main(m)
        except IndexError:
            pass
        if k in wanted:
            words = {**mem.seen, **{lc.lr.IO + j: w for j, w in enumerate(inputs[k])}}
            out.append(move_off_probe(rows[0], words, mem.written))
    return out


#: The Leslie and the multi-tap reverb keep words at NW `0xE0500..`, where the probe's code lies in
#: the simulator (short words `0x1C0ABE..`). The simulator also drops writes at and above `0xB8000`,
#: `0xC4000` and `0xE4000` in L1 blocks 1, 2 and 3, and does not read L2 (measured,
#: `docs/research/sharc-fx-sim-diff.md`), so moved words have to land below those limits.
PROBE_CODE = range(0xE0500, 0xE0800)
MOVE = 0x3400
MOVES = ((PROBE_CODE, MOVE),)
#: The reverb: delay lines from L2 to block 1, block 3 words up by `0x1000`, the top of block 3 down.
REVERB_MOVES = ((range(0x8020000, 0x8025000), 0xB2000 - 0x8020000), (range(0xE0000, 0xE1000), 0x1000),
                (range(0xE7400, 0xE7800), 0xE2400 - 0xE7400))


def move_off_probe(regs, words, written, moves=MOVES):
    def moved(v):
        return next((v + delta for where, delta in moves if v in where), v)

    regs = {**regs, **{k: [moved(x) for x in regs[k]] for k in 'ib'}}
    return regs, {moved(a): moved(v) for a, v in words.items()}, {moved(a) for a in written}


#: The reverb's tap lists (PM `0x9437A..`): some modify words carry `+-0x40000000`, which cancels
#: over a pair and puts the read between them outside the simulator's memory.
TAP_WORDS = range(0x9437A, 0x943B0)
#: The PNO copy of the wrapper (`0x120DFF`) reads its own copy of those lists here.
PNO_TAP_BASE = 0x95000


def with_pno_taps(memory):
    """`memory` plus its tap words at the PNO copy's addresses."""
    moved = {a - TAP_WORDS.start + PNO_TAP_BASE: v for a, v in memory.items() if a in TAP_WORDS}
    return {**memory, **moved}


def tap_without_flag(word):
    """`word` less its multiple of `0x40000000`, if what is left is a short step; else `word`."""
    step = (word + 0x20000000) % 0x40000000 - 0x20000000
    return step & 0xFFFFFFFF if abs(step) < 0x10000 else word


#: What the piano wrapper (`0x1211C1`) reads and writes beyond the core: two gains and the dry
#: factor in the context (offsets from `I1`), and the two samples it mixes into (offsets from `I0`).
PIANO_CTX_OFFSETS = (-28, 42, 43)
PIANO_IO_OFFSETS = (0, 2)


def piano_words(rnd, context, io):
    """`(memory, written)` the piano wrapper needs on top of the multi-tap scenario."""
    from fx_biquad_check import bits

    words = {context + k: bits(rnd.uniform(-1, 1)) for k in PIANO_CTX_OFFSETS}
    words.update({io + k: bits(rnd.uniform(-1, 1)) for k in PIANO_IO_OFFSETS})
    return words, {io + k for k in PIANO_IO_OFFSETS}


def reverb_scenarios(fx2, types, calls, piano=None):
    """Multi-tap reverb wrapper `0x120FDB`: the instance of `fx_rvbmulti.layout` per type (image row,
    ARM type words, amount), noise input, state as the Python model (word for word with the oracle)
    leaves it before each wanted call."""
    import fx_model_rvbmulti as model
    import fx_rvbmulti as rm
    import fx_rvbmulti_check as rc
    from fx_pe import parse_traces, wd

    wanted = sorted(calls)
    frames = rc.frames_noise(wanted[-1] + 1)
    out = []
    for kind in types:
        first = parse_traces(rc.oracle(fx2, BINARY[0], kind, frames[:1], 63, True))[0][0]
        mem = recording(rc.Mem)(Path(fx2).read_bytes(), rm.layout(fx2, kind, 63))
        mem.start_call()
        for a in TAP_WORDS:
            if tap_without_flag(mem[a]) != mem[a]:
                mem[a] = tap_without_flag(mem[a])
        m = rc.entry_machine(first, mem, None)
        for k in range(wanted[-1] + 1):
            inputs = {rc.IN_ADDR + j: w for j, w in enumerate(frames[k])}
            mem.update(inputs)
            m.ir.update({'i0': rc.IN_ADDR, 'i1': rm.CTX, 'm0': 0, 'm1': 1, 'm2': 2, 'm9': 1, 'm10': 2})
            regs = {'r': [wd(x) for x in m.x], 's': [wd(x) for x in m.y], **{c: [m.ir['%s%d' % (c, n)] for n in range(16)] for c in 'imlb'}}
            mem.start_call()
            model.wrapper(m)
            if k in wanted:
                seen, written = with_pno_taps({**mem.seen, **inputs}), mem.written
                if piano:
                    extra, mixed = piano_words(piano, rm.CTX, rc.IN_ADDR)
                    seen, written = {**seen, **extra}, set(written) | mixed
                out.append(move_off_probe(regs, seen, written, REVERB_MOVES))
    return out


#: Buffers of the spring reverb scenario, below the addresses the simulator drops.
SPRING_BUFFERS = {'LA': 0xB2000, 'LB': 0xB2100, 'AP': 0xB2200, 'ST': 0xB3000, 'PMT': 0xB3200}
SPRING_WRAP = 0x12435C


def spring_scenario(rnd, rvb_type):
    """`(memory, written)` of one call of the spring reverb wrapper `0x12435C` (two frames) as
    `fx_rvbcore_check.py` lays it out, with 16 / 24 word delay lines and every buffer word random."""
    import fx_rvbcore_check as sp

    for name, address in SPRING_BUFFERS.items():
        setattr(sp, name, address)

    def noise():
        return sp.fb.bits(rnd.uniform(-1, 1))

    mem = sp.layout(rvb_type, rnd.randrange(1 << 30), short=True)
    for lo, n in (('LA', 24), ('LB', 32), ('AP', 2 * sp.LEN_AP + 8), ('ST', 0x180)):
        mem.update({SPRING_BUFFERS[lo] + k: noise() for k in range(n)})
    frame = [noise() for _ in range(4)]
    mem.update({sp.IN_ADDR + k: w for k, w in enumerate(frame)})
    model = sp.Missing(mem, default=0)
    ir = {'%s%d' % (c, n): 0 for c in 'imlb' for n in range(16)}
    ir.update({'i0': sp.IN_ADDR, 'i1': sp.CTX, 'm1': 1, 'm2': 2, 'm7': sp.M32, 'm9': 1, 'm10': 2, 'm15': sp.M32})
    m = sp.Machine(model, ir)
    m.x[0], m.y[0], m.x[4], m.y[4] = frame
    sp.core.run(m)
    return mem, set(m.written)


def spring_registers(regs):
    """The pass registers with the context `0x12435C` expects (`fx_rvbcore_check.run_calls`)."""
    import fx_rvbcore_check as sp

    return {**regs, 'i0': sp.IN_ADDR, 'i1': sp.CTX, 'm0': 0, 'm2': 2, 'm9': 1}


BINARY = [None]   # path of the built `sharc-fx`, set by fx_sim_diff
