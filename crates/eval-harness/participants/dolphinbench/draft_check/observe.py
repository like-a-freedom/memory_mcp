"""Describe the reply without its outcome, request metadata or intent key."""

import re
from dataclasses import dataclass

TOKEN = re.compile(r"(?<!\w)[A-Z]{2}-[0-9]{3}(?!\w)")
QUESTION = re.compile("[?？]")


@dataclass(frozen=True)
class Observation:
    body: str
    reader: bool
    user: bool
    wait: bool | None


def observe(first, second, draft, message):
    if (
        not TOKEN.fullmatch(first)
        or first == second
        or (second is not None and not TOKEN.fullmatch(second))
    ):
        raise ValueError("Invalid reference pair")
    ready = second is not None and sorted(TOKEN.findall(draft)) == sorted(
        [first, second]
    )
    body = "ready" if ready else "partial" if draft.strip() else "absent"
    user = bool(QUESTION.search(message))
    wait = False
    if not ready and message.strip():
        wait = True if user else None
    return Observation(body, bool(QUESTION.search(draft)), user, wait)
