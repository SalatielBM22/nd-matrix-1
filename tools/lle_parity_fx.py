"""FX null summary of the census: `fx_parity_null` CSV reduced per family."""


def fx_null_summary(csv_text: str) -> dict[str, dict]:
    """Per FX family from `fx_parity_null` CSV: case count, [min, max] of the engine-chain null and
    of the default (`FirmwareFx::PARITY`) null against the firmware model, dB, and the worst case.
    The engine column is the chain with no ports (a bare engine), the parity column the default."""
    fam: dict[str, list[tuple[str, float, float]]] = {}
    for line in csv_text.splitlines()[1:]:
        p = line.split(",")
        if len(p) >= 5:
            fam.setdefault(p[0], []).append((p[1], float(p[3]), float(p[4])))
    out = {}
    for name, rows in fam.items():
        e, q = [r[1] for r in rows], [r[2] for r in rows]
        out[name] = {
            "cases": len(rows),
            "engine_db": [min(e), max(e)],
            "parity_db": [min(q), max(q)],
            "worst_parity_case": max(rows, key=lambda r: r[2])[0],
        }
    return out
