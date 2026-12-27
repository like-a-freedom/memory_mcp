"""Run the registered offline diagnostic and verify previous exports on replay."""

import hashlib
import json
from collections import Counter
from pathlib import Path

from draft_check.effects import controls
from draft_check.report import compare

INPUTS = Path(__file__).resolve().parents[5] / "docs/evals/draft-check"


def run(root, out):
    data = {
        f"{kind}-{block}.json": (root / f"{kind}-{block}.json").read_bytes()
        for block in ("a", "b")
        for kind in ("letters", "intent")
    }
    digests = sorted(
        f"{hashlib.sha256(raw).hexdigest()}  {name}" for name, raw in data.items()
    )
    manifest = (root / "inputs.sha256").read_bytes()
    if digests != sorted(manifest.decode().splitlines()):
        raise ValueError("Unexpected input digest")
    pairs, blocks = [], {}
    for block in ("a", "b"):
        letters = json.loads(data[f"letters-{block}.json"])
        key = json.loads(data[f"intent-{block}.json"])
        if Counter(r["language"] for r in letters) != {"en": 12, "ru": 12} or set(
            key
        ) != {f"{block}{i:02}" for i in range(1, 25)}:
            raise ValueError("Invalid study block")
        rows, blocks[block] = compare(letters, key)
        pairs.extend(rows)

    effects = controls()
    ok = len(effects) == 8 and all(r["matched"] for r in effects.values())
    decision = {
        "study": {
            "adapter": "draft_check/1",
            "manifest_sha256": hashlib.sha256(manifest).hexdigest(),
            "bytes": sum(map(len, data.values())),
            "selection": "all",
            "label_trust": "weak",
            "source": "Independent synthetic correspondence with author intent, without independent adjudication",
        },
        "blocks": blocks,
        "effects_ok": ok,
        "eligible": ok and all(b["eligible"] for b in blocks.values()),
    }
    out.mkdir(exist_ok=True)
    path = out / "decision.json"
    payload = dict(decision, pairs=pairs, effects=effects)
    raw = (json.dumps(payload, indent=2, sort_keys=True) + "\n").encode()
    if path.exists():
        if path.read_bytes() != raw:
            raise ValueError("Report drift")
    else:
        with path.open("xb") as f:
            f.write(raw)
    return decision


if __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--output", type=Path, required=True)
    print(json.dumps(run(INPUTS, parser.parse_args().output)))
