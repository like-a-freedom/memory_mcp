"""Offline only. Capture and validate one disposable store per topic."""

import argparse
import json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from action_choice_live import read
from comparison.evidence import ARMS, LETTERS, capture, packets
from release import HERE
from replay_evidence import current_binary

INPUTS = HERE.parents[3] / "docs/evals/word-overlap"


def histories():
    panel = read(INPUTS / "histories.json")
    if (
        len(panel) != 24
        or len({h["topic"] for h in panel}) != 24
        or any(
            set(h) != {"topic", "request", "messages"}
            or len(h["messages"]) != len(LETTERS)
            or len(set(h["messages"])) != len(LETTERS)
            for h in panel
        )
    ):
        raise ValueError("Expected 24 independent six-message inputs")
    return panel


def views(output):
    archive = read(output / "evidence.json")
    if archive["histories"] != histories():
        raise ValueError("Changed histories")
    return [
        packets(history, wire)
        for history, wire in zip(histories(), archive["records"], strict=True)
    ]


def prepare(binary, output):
    output.mkdir(mode=0o700)
    panel = histories()

    def observe(row):
        i, history = row
        wire = capture(binary, history, ARMS[i % 2])
        packets(history, wire)
        return wire

    with current_binary(binary) as build, ThreadPoolExecutor(max_workers=4) as workers:
        records = list(workers.map(observe, enumerate(panel)))
    with (output / "evidence.json").open("x") as f:
        json.dump(
            {**build, "histories": panel, "records": records},
            f,
            ensure_ascii=False,
        )
    print("Verified pairs", len(views(output)))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    prepare(args.binary.resolve(strict=True), args.output)
