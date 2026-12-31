"""Capture the registered study once, then audit offline without another call."""

import hashlib
import json
from concurrent.futures import ThreadPoolExecutor, as_completed

from action_choice_live import export
from binding import owner_first as opening
from binding import panel
from binding import responsibility as transfer
from binding.capture import collect, lookup_first, replay
from binding.report import by_request, compare, summary
from release import HERE, sha
from replay_evidence import current_binary


def schedule(study=panel):
    data = study.INPUTS
    families = json.loads((data / "families.json").read_bytes())
    layouts = json.loads((data / "answers.json").read_bytes())
    if (
        len(families) != 4
        or len(layouts) != 12
        or len({f["target"] for f in families}) != 4
    ):
        raise ValueError("Unexpected panel size")
    variants = [{"layout": k, **variant} for k in layouts for variant in study.VARIANTS]
    for i, f in enumerate(families):
        for j, variant in enumerate(variants):
            params = {"answer": layouts[variant["layout"]]} if study is opening else {}
            story, key = study.material(f, **variant, **params)
            for mirror in (False, True):
                order = i + j + mirror
                if study is opening:
                    order += j // len(study.VARIANTS)
                lookup_before_page = bool(order % 2)
                meta = {
                    "history": i * len(variants) + j,
                    "block": i // 2 + 1,
                    "target": f["target"],
                    **variant,
                    "mirror": mirror,
                }
                yield meta, story, key, lookup_before_page


def _capture(binary, out, journal, cases, server_sha256, *, owner_first):
    out.mkdir(mode=0o700)

    def observe(case):
        meta, story, _, lookup_before_page = case
        return collect(binary, story, meta["mirror"], lookup_before_page)

    with (
        current_binary(binary, expected_sha256=server_sha256) as build,
        journal.open("xb") as file,
        ThreadPoolExecutor(max_workers=4) as pool,
    ):
        if owner_first:
            # Pin this build separately before any store is created.
            _seal(out / "server.json", build)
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
    return build


def fingerprint(data=panel.INPUTS):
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


def run(
    out, binary=None, *, responsibility=False, owner_first=False, server_sha256=None
):
    if responsibility and owner_first:
        raise ValueError("Select one comparison")
    study = opening if owner_first else transfer if responsibility else panel
    inputs = fingerprint(study.INPUTS)
    cases = list(schedule(study))
    identity = {}
    if owner_first:
        encoded = json.dumps(
            cases, ensure_ascii=False, sort_keys=True, separators=(",", ":")
        ).encode()
        identity = {
            "corpus": hashlib.sha256(encoded).hexdigest(),
            "label_trust": "weak",
        }
    journal = out / "sessions.jsonl"
    manifest = out / "manifest.json"
    if binary:
        build = _capture(
            binary, out, journal, cases, server_sha256, owner_first=owner_first
        )
        _seal(
            manifest,
            {**identity, **build, "inputs": inputs, "journal": sha(journal)},
        )
    frozen = json.loads(manifest.read_bytes())
    if server_sha256 is not None and frozen.get("server") != server_sha256:
        raise ValueError("Unexpected server binary in manifest")
    if owner_first:
        registration = out / "server.json"
        if registration.exists():
            expected = json.loads(registration.read_bytes())
            if expected != {k: frozen.get(k) for k in ("server", "server_version")}:
                raise ValueError("Registered binary and manifest differ")
        elif (
            "server_version" in frozen
            or frozen.get("server") != opening.ORIGINAL_SERVER_SHA256
        ):
            raise ValueError("Missing or unexpected server binary registration")
    if (
        any(frozen.get(k) != v for k, v in identity.items())
        or inputs != frozen["inputs"]
        or fingerprint(study.INPUTS) != inputs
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
                for row in compare(story["requests"][q], texts, key, paths):
                    rows.append(
                        {
                            **identity,
                            **meta,
                            "question": q,
                            "lookup_first": lookup_first(lookup_before_page, q),
                            **row,
                        }
                    )
    groups, result = summary(rows, owner_first=owner_first)
    if owner_first:
        groups = [{**identity, **group} for group in groups]
        result.update(identity)
        export(out / "by-request.csv", [{**identity, **g} for g in by_request(rows)])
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
        "--server-sha256",
        help="Require a predeclared build for collection or offline replay",
    )
    studies = parser.add_mutually_exclusive_group()
    studies.add_argument(
        "--owner-first",
        action="store_true",
        help="Compare role and topic openings with paging",
    )
    studies.add_argument(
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
                server_sha256=args.server_sha256,
                responsibility=args.responsibility,
                owner_first=args.owner_first,
            )
        )
    )
