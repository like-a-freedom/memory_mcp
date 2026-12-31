"""Pin server builds for new captures and verify frozen retrieval evidence."""

import subprocess
import tomllib
from contextlib import contextmanager

from release import HERE, sha


def workspace_version():
    """Use the package that produces memory_mcp, independently of the harness."""
    with (HERE.parents[2] / "memory-mcp" / "Cargo.toml").open("rb") as manifest:
        return tomllib.load(manifest)["package"]["version"]


@contextmanager
def replay_binary(path):
    """Only emit a result if the executable still matches the opening digest."""
    digest = sha(path)
    yield digest
    if sha(path) != digest:
        raise ValueError("Replay binary changed")


def current_binary(path, *, expected_sha256=None):
    """Require the checked-out release for new observations."""
    return checked_binary(
        path, version=workspace_version(), expected_sha256=expected_sha256
    )


@contextmanager
def checked_binary(path, *, version, expected_sha256=None):
    """Check the selected release and digest before collection or frozen replay."""
    with replay_binary(path) as digest:
        if expected_sha256 is not None and digest != expected_sha256:
            raise ValueError("Unexpected server binary")
        identity = subprocess.check_output(
            [path, "--version"], env={}, text=True, timeout=10
        ).strip()
        if identity != f"memory_mcp {version}":
            raise ValueError(
                f"Unexpected server version. Expected memory_mcp {version}"
            )
        yield {"server": digest, "server_version": version}


def verified_fragments(body, mapping, texts, *, allow_unavailable=False):
    """Resolve each visible excerpt against the frozen session, in Unicode scalars."""
    primary = body["items"]
    fragments = []
    for pos, item in enumerate(primary + body.get("other_matches", [])):
        extra = pos >= len(primary)
        if item.get("status") == "unavailable":
            if allow_unavailable and not extra:
                continue
            raise ValueError("Unavailable source in search results")
        key = mapping.get(item.get("id"))
        default = body.get("source_offset") if pos == 0 and not extra else 0
        start = item.get("preview_offset", default)
        text = item.get("content")
        if (
            key not in texts
            or not isinstance(text, str)
            or not text
            or type(start) is not int
            or start < 0
            or not texts[key].startswith(text, start)
        ):
            raise ValueError("Unverified source or fragment")
        fragments.append((key, start, start + len(text), extra))
    return fragments


def applied_window(page):
    """Keep the applied filter when an inferred axis is later made explicit."""
    window = page.get("window") or {}
    return {key: window[key] for key in ("axis", "from", "before") if key in window}


def check_scope(body, args, clocks, *, within=None):
    """Keep cutoffs and filters stable across refinements and continuations."""
    # Compare canonical server timestamps verbatim. Python datetime truncates
    # sub-microsecond differences between two distinct store revisions.
    for key in ("valid_at", "known_at"):
        stamp = body.get(key)
        if not isinstance(stamp, str) or not stamp.strip():
            raise ValueError("Missing replay clock")
        if key in clocks and stamp != clocks[key]:
            raise ValueError("Replay clock drift")
        if within is not None and stamp != within[key]:
            raise ValueError("Replay clock drift")
    snapshot = body.get("snapshot")
    if not isinstance(snapshot, str) or not snapshot.strip():
        raise ValueError("Missing replay snapshot")
    expected = within["snapshot"] if within is not None else args.get("snapshot")
    if expected is not None and snapshot != expected:
        raise ValueError("Replay snapshot changed")
    if "cursor" in body and (
        not isinstance(body["cursor"], str) or not body["cursor"].strip()
    ):
        raise ValueError("Invalid replay cursor")
    # A range without an axis can be explicitly declined. It remains
    # unapplied across continuations and must never count as a filter.
    ambiguous = "ambiguous_axis" in body.get("limitations", [])
    if ambiguous and "window" in body:
        raise ValueError("Contradictory replay window")
    if "cursor" not in args:
        requested = args.get("window")
        if ambiguous:
            if (
                not isinstance(requested, dict)
                or requested.get("axis") is not None
                or not any(k in requested for k in ("from", "before"))
            ):
                raise ValueError("Unexpected ambiguous window")
        elif ("window" in args) != bool(applied_window(body)):
            raise ValueError("Unexpected applied window")
    if within is not None and (
        applied_window(body) != applied_window(within)
        or ambiguous != ("ambiguous_axis" in within.get("limitations", []))
    ):
        raise ValueError("Replay window changed")
