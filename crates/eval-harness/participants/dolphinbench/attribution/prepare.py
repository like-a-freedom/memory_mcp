"""Collect paired views from isolated MCP stores without model access."""

import argparse
import json
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from attribution.evidence import capture, packets
from release import HERE
from replay_evidence import replay_binary

INPUTS = HERE.parents[3] / "docs/evals/attribution"


def cases():
    return [
        case
        for file in ("people.json", "time.json")
        for case in json.loads((INPUTS / file).read_bytes())
    ]


def prepare(binary, output):
    output.mkdir(mode=0o700)
    panel = cases()
    with replay_binary(binary) as server:
        version = subprocess.check_output(
            [binary, "--version"], text=True, timeout=10
        ).strip()
        if version != "memory_mcp 3.5.0":
            raise ValueError("Unexpected server version")

        def observe(sources):
            raw = capture(binary, sources)
            packets(sources, raw)
            return raw

        with ThreadPoolExecutor(max_workers=4) as workers:
            records = list(workers.map(observe, (c["sources"] for c in panel)))
    with (output / "evidence.json").open("x") as file:
        json.dump(
            {"server": server, "cases": panel, "records": records},
            file,
            ensure_ascii=False,
        )
    print("Histories with verified full readback:", len(records))


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    prepare(args.binary.resolve(strict=True), args.output)


if __name__ == "__main__":
    main()
