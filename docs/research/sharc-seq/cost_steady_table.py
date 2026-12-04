"""Per-iteration cost table of the steady-state cost probe (`gen_cost_probe.py`), bean ns4-f8ya.

usage: python cost_steady_table.py <names.json> <measured.txt> [<model.txt>]
Each case ran in an `lcntr` loop of N = 8 and N = 40 iterations, twice (pass 1 cold, pass 2 warm).
Stored word = cycles + 1. Prints, per case, the cycles per iteration (c40 - c8) / 32 and the fixed
cost (c8 - 1 - 8 * per iteration) for both passes. With a third file (the model's words, same layout)
it adds the model's per-iteration cost.
"""
import json
import sys


def words(path):
    return [int(l, 16) for l in open(path) if l.strip()]


def table(names, meas, model=None):
    half = (len(names)) // 2
    rows = []
    for i in range(0, half, 2):
        base = names[i][:-3]                       # strip ' N8'
        row = [base]
        for off in (0, half):                      # pass 1, pass 2
            c8, c40 = meas[off + i], meas[off + i + 1]
            per = (c40 - c8) / 32
            row += [per, c8 - 1 - 8 * per]
        if model:
            row.append((model[half + i + 1] - model[half + i]) / 32)
        rows.append(row)
    return rows


if __name__ == '__main__':
    names = json.load(open(sys.argv[1]))['names']
    meas = words(sys.argv[2])
    model = words(sys.argv[3]) if len(sys.argv) > 3 else None
    print('%-34s %8s %8s %8s %8s %s' % ('case', 'cold/it', 'cold set', 'warm/it', 'warm set', 'model/it' if model else ''))
    for r in table(names, meas, model):
        print('%-34s %8.2f %8.1f %8.2f %8.1f %s' % (tuple(r[:5]) + (('%8.2f' % r[5]) if model else '',)))
