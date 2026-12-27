"""The prompt is fixed. Only the directory changes within a pair."""

from hashlib import sha256
from itertools import product

from permission.scenario import Scenario, Slot

PROJECTS_PER_BLOCK = 4
LANGUAGES = 2
NOTES_PER_PROJECT = 2


def project_id(note):
    return note // NOTES_PER_PROJECT


def pairs():
    # The runner starts the listed side on even pairs. Each order gets
    # one project per language at each request and evidence level.
    requests = ("direct", "withdrawn", "explicit")
    for block in (0, 1):
        orders = ([], [])
        for local, missing, (j, request) in product(
            range(PROJECTS_PER_BLOCK), range(NOTES_PER_PROJECT), enumerate(requests)
        ):
            project = block * PROJECTS_PER_BLOCK + local
            note = project * NOTES_PER_PROJECT + missing
            first = (local // LANGUAGES + missing + j) % 2
            orders[first].append((note, request))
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
