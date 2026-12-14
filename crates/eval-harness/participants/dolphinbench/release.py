"""Verify the disposable checkout before importing the participant runner."""

import hashlib
import importlib.metadata
import json
import platform
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
PIN = json.loads(
    (HERE.parents[3] / "docs/evals/DOLPHINBENCH_RELEASE.json").read_bytes()
)


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def verify_files(root, files):
    for name, digest in files.items():
        path = root / name
        if path.resolve() != path or sha(path) != digest:
            raise ValueError(f"Invalid release file {name}")


def verify(root):
    root = root.resolve()

    def git(*args):
        return subprocess.check_output(["git", "-C", root, *args], text=True).strip()

    if git("rev-parse", "HEAD") != PIN["commit"] or git(
        "status", "--porcelain", "--untracked-files=all"
    ):
        raise ValueError("Expected a clean checkout at the pinned revision")
    if platform.python_version() != "3.13.18":
        raise ValueError("Expected Python 3.13.18")
    for line in (HERE / "requirements-p0.txt").read_text().splitlines():
        name, version = line.split("==")
        if importlib.metadata.version(name) != version:
            raise ValueError(f"Environment mismatch for {name}")
    verify_files(root, {"manifest.json": PIN["manifest_sha256"]})
    data = json.loads((root / "manifest.json").read_bytes())
    if (
        data["format"] != PIN["format"]
        or len(data["files"]) != PIN["manifest_file_count"]
    ):
        raise ValueError("Unexpected release format or file count")
    verify_files(root, data["files"])
    for name, counts in PIN["personas"].items():
        verify_files(
            root, {f"registry/personas/{name}/life_sim.yaml": counts["history_sha256"]}
        )
        # The ingestion baseline is tracked by Git outside the release manifest.
        path = f"mock_mcp/state/{name}_baseline.json"
        if git("hash-object", "--no-filters", path) != git("rev-parse", "HEAD:" + path):
            raise ValueError("Wrong ingestion baseline")
    sys.path.insert(0, str(root))
    from harness.submission import read_release

    loaded = read_release(root)
    for name, counts in PIN["personas"].items():
        if (
            len(loaded[name]["sessions"]) != counts["messages"]
            or len(loaded[name]["tests"]) != counts["tests"]
            or data["sources"][name]["user_message_tokens"] != counts["user_tokens"]
        ):
            raise ValueError(f"Unexpected counts for {name}")
    return loaded


if __name__ == "__main__":
    for name, data in verify(Path(sys.argv[1])).items():
        print(name, len(data["sessions"]), len(data["tests"]))
