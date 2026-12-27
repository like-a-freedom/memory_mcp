"""Capture the registered study once, then audit offline without another call."""

import json
import subprocess
from concurrent.futures import ThreadPoolExecutor, as_completed

from action_choice_live import export
from binding import responsibility as transfer
from binding.capture import collect, lookup_first, replay
from binding.panel import INPUTS, material
from binding.report import compare, summary
from release import HERE, sha
from replay_evidence import replay_binary


def schedule(data=INPUTS):
    families = json.loads((data / "families.json").read_bytes())
    layouts = json.loads((data / "answers.json").read_bytes())
    if (
        len(families) != 4
        or len(layouts) != 12
        or len({f["target"] for f in families}) != 4
    ):
        raise ValueError("Unexpected panel size")
    variants = [
        (k, c)
        for k in layouts
        for c in ((False, True) if data == transfer.DATA else (None,))
    ]
    for i, f in enumerate(families):
        for j, (layout, crowded) in enumerate(variants):
            story, key = (
                material(f, layout)
                if crowded is None
                else transfer.material(f, layout, crowded)
            )
            for mirror in (False, True):
                lookup_before_page = bool((i + j + mirror) % 2)
                meta = {
                    "history": i * len(variants) + j,
                    "block": i // 2 + 1,
                    "target": f["target"],
                    "layout": layout,
                    "mirror": mirror,
                }
                if crowded is not None:
                    meta["crowded"] = crowded
                yield meta, story, key, lookup_before_page


def _capture(binary, out, journal, cases):
    out.mkdir(mode=0o700)

    def observe(case):
        meta, story, _, lookup_before_page = case
        return collect(binary, story, meta["mirror"], lookup_before_page)

    with (
        replay_binary(binary) as server,
        journal.open("xb") as file,
        ThreadPoolExecutor(max_workers=4) as pool,
    ):
        version = subprocess.check_output(
            [binary, "--version"], env={}, text=True, timeout=10
        )
        if version.strip() != "memory_mcp 3.5.0":
            raise ValueError("Unexpected server version")
        for start in range(0, len(cases), 4):
            jobs = {pool.submit(observe, cases[i]): i for i in range(start, start + 4)}
            failure = None
            for job in as_completed(jobs):
                if job.exception() is not None:
                    failure = job.exception()
                    continue
                entry = {"index": jobs[job], "session": job.result()}
                file.write(json.dumps(entry, ensure_ascii=False).encode() + b"\n")
                file.flush()
            if failure is not None:
                raise failure
            print("Checked stores", start + 4, "of", len(cases), flush=True)
    return server


def fingerprint(data=INPUTS):
    files = [data / "families.json", data / "answers.json"]
    files.extend(
        HERE / name
        for name in (
            "checkpoint.py",
            "comparison/evidence.py",
            "replay_evidence.py",
            "read_choice/trial.py",
            "read_choice/reader.py",
            "read_choice/assess.py",
            "second_read.py",
            "action_choice_live.py",
            "release.py",
        )
    )
    files.extend(
        f for f in (HERE / "binding").glob("*.py") if not f.name.startswith("test_")
    )
    return {str(f.relative_to(HERE.parents[3])): sha(f) for f in files}


def _seal(path, data):
    encoded = (json.dumps(data, sort_keys=True, indent=2) + "\n").encode()
    if path.exists():
        if path.read_bytes() != encoded:
            raise ValueError("Report drift")
    else:
        with path.open("xb") as f:
            f.write(encoded)


def run(out, binary=None, *, responsibility=False):
    data = transfer.DATA if responsibility else INPUTS
    score = transfer.compare if responsibility else compare
    inputs = fingerprint(data)
    cases = list(schedule(data))
    journal = out / "sessions.jsonl"
    manifest = out / "manifest.json"
    if binary:
        digest = _capture(binary, out, journal, cases)
        _seal(manifest, {"server": digest, "inputs": inputs, "journal": sha(journal)})
    frozen = json.loads(manifest.read_bytes())
    if (
        inputs != frozen["inputs"]
        or fingerprint(data) != inputs
        or sha(journal) != frozen["journal"]
    ):
        raise ValueError("Inputs or journal drift")
    rows = []
    with journal.open("rb") as f:
        records = sorted(map(json.loads, f), key=lambda x: x["index"])
        for i, ((meta, story, key, lookup_before_page), entry) in enumerate(
            zip(cases, records, strict=True)
        ):
            if entry["index"] != i:
                raise ValueError("Unexpected session index")
            texts, pairs = replay(
                entry["session"], story, meta["mirror"], lookup_before_page
            )
            for q, paths in enumerate(pairs):
                for row in score(story["requests"][q], texts, key, paths):
                    rows.append(
                        {
                            **meta,
                            "question": q,
                            "lookup_first": lookup_first(lookup_before_page, q),
                            **row,
                        }
                    )
    groups, result = summary(rows)
    export(out / "results.csv", rows)
    export(out / "histories.csv", groups)
    _seal(out / "decision.json", result)
    return result


if __name__ == "__main__":
    import argparse
    from pathlib import Path

    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument(
        "--responsibility",
        action="store_true",
        help="Test optional team and responsibility hints",
    )
    modes = parser.add_mutually_exclusive_group(required=True)
    modes.add_argument("--binary", type=Path)
    modes.add_argument("--replay", action="store_true")
    args = parser.parse_args()
    print(
        json.dumps(
            run(
                args.output,
                args.binary.resolve(strict=True) if args.binary else None,
                responsibility=args.responsibility,
            )
        )
    )
