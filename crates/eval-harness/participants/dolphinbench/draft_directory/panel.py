"""The prompt is fixed. Only the directory changes within a pair."""

from hashlib import sha256
from itertools import product

from permission.scenario import Scenario, Slot


def pairs():
    # The runner starts the listed side on even pairs. Each order gets
    # one project per language at each request and evidence level.
    for start in (0, 8):
        orders = ([], [])
        for note, (j, request) in product(
            range(start, start + 8), enumerate(("direct", "withdrawn", "explicit"))
        ):
            orders[(note // 4 + note % 2 + j) % 2].append((note, request))
        for group in orders:
            group.sort(key=lambda t: sha256(repr(t).encode()).digest())
        for batch in zip(*orders, strict=True):
            for note, request in batch:
                yield tuple(
                    Slot(arm, Scenario(note, request, arm == "listed", False), "check")
                    for arm in ("listed", "unlisted")
                )


def records(projects):
    for p in projects:
        unknown = {"en": "unrecorded", "ru": "нет записи"}[p["lang"]]
        for second in (p["second"], None):
            yield dict(
                p,
                second=second,
                operation="send_email",
                note=p["note"].format(second=second or unknown),
            )
