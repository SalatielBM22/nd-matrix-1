"""Comparison of the simulator's and the model's result lines of `fx_sim_diff.py`."""
import struct

import census_diff as cd


def word_name(j, names, n_state, watched):
    if j < n_state:
        return names[j]
    if j < n_state + cd.SCR_WORDS:
        return 'scr%d' % (j - n_state)
    return 'dm%X' % watched[j - n_state - cd.SCR_WORDS]


# STKYx/STKYy bit 22, "PC stack empty": the simulator reaches the routine through the C runtime's own
# calls, the model harness starts with an empty PC stack, so after the routine returns only the model
# has it set. A probe artefact, not a model difference.
PCEM = 1 << 22


def same_word(name, p, q):
    if name in ('stky', 'stkyy'):
        return int(p, 16) | PCEM == int(q, 16) | PCEM
    return p == q


def compare(sim, model, names, n_state, watched):
    """List of `(case, [(word name, sim, model)])` of the cases that differ."""
    bad = []
    for i, (x, y) in enumerate(zip(sim, model)):
        if x == y:
            continue
        xs, ys = x.split(), y.split()
        if len(xs) != len(ys):
            bad.append((i, [('line', x[:80], y[:80])]))
            continue
        d = [(word_name(j, names, n_state, watched), p, q) for j, (p, q) in enumerate(zip(xs, ys))]
        d = [(w, p, q) for w, p, q in d if not same_word(w, p, q)]
        if d:
            bad.append((i, d))
    return bad


FLAG_WORDS = ('astat', 'astaty', 'stky', 'stkyy')


def beyond_flags(bad):
    """Cases of `compare` that differ in something other than the flag and sticky registers, whose
    write masks differ between the 21489 and SHARC+ (`sharc-plus.md`)."""
    return [(i, [d for d in words if d[0] not in FLAG_WORDS]) for i, words in bad
            if any(d[0] not in FLAG_WORDS for d in words)]


def ulps(diffs):
    """Largest float difference of the differing DM words, as `(abs, relative)`."""
    worst = (0.0, 0.0)
    for name, p, q in diffs:
        if name in FLAG_WORDS:
            continue
        try:
            x, y = (struct.unpack('>f', bytes.fromhex(v))[0] for v in (p, q))
        except (ValueError, struct.error):
            continue
        d = abs(x - y)
        if d == d:
            worst = max(worst, (d, d / max(abs(x), abs(y), 1e-30)))
    return worst
