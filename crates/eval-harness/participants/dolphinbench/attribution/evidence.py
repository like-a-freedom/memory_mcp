"""Capture the same sources at two levels of detail, with no access to the key."""

from contextlib import closing
from dataclasses import dataclass
from pathlib import Path
from string import ascii_uppercase
from tempfile import TemporaryDirectory

from checkpoint import Server, accepted
from quote_probe import collect
from replay_evidence import check_scope, verified_fragments


@dataclass(frozen=True)
class Packet:
    texts: dict[str, str]
    visible: frozenset[str]
    truncated: tuple[str, ...]

    def request(self, question):
        return {
            "request": question,
            "evidence": self.texts,
            "truncated_sources": list(self.truncated),
        }


def capture(binary, sources):
    items = [{"content": "\n".join(parts)} for parts in sources]
    with TemporaryDirectory(prefix="attribution-") as root:
        db = Path(root) / "db"
        with closing(Server(binary, db, True)) as writer:
            receipts = writer.call("remember", {"items": items})["structuredContent"][
                "results"
            ]
            ids = accepted(len(items), receipts)
            names = dict(zip(ids, range(len(items)), strict=True))
            if len(names) != len(items):
                raise ValueError("Duplicate source")
        with closing(Server(binary, db, False)) as reader:
            overview = collect(reader, {"ids": ids, "detail": "overview"}, names)[
                "pages"
            ]
            snapshot = overview[0]["structuredContent"]["snapshot"]
            full = collect(
                reader, {"ids": ids, "detail": "full", "snapshot": snapshot}, names
            )["pages"]
            return {"receipts": receipts, "overview": overview, "full": full}


def packets(sources, archive):
    ids = accepted(len(sources), archive["receipts"])
    labels = dict(zip(ids, ascii_uppercase[: len(sources)], strict=True))
    originals = {
        k: "\n".join(parts) for k, parts in zip(labels.values(), sources, strict=True)
    }
    result = {}
    first = archive["overview"][0]["structuredContent"]
    for view in ("overview", "full"):
        observed = dict.fromkeys(labels.values(), "")
        for index, reply in enumerate(archive[view]):
            page = reply["structuredContent"]
            if reply.get("isError") or bool(page.get("cursor")) != (
                index + 1 < len(archive[view])
            ):
                raise ValueError("Invalid recall page sequence")
            check_scope(page, {}, {}, within=first)
            for label, start, end, extra in verified_fragments(page, labels, originals):
                if extra or start != len(observed[label]):
                    raise ValueError("Noncontiguous source fragment")
                observed[label] += originals[label][start:end]
        texts = {}
        visible = set()
        truncated = []
        for key, parts in zip(labels.values(), sources, strict=True):
            original = originals[key]
            text = observed[key]
            if text != original:
                if view == "full" or not text or not original.startswith(text):
                    raise ValueError("Source readback mismatch")
                truncated.append(key)
            for i, clause in enumerate(text.splitlines(), 1):
                name = f"{key}{i}"
                texts[name] = clause
                if clause == parts[i - 1]:
                    visible.add(name)
        result[view] = Packet(texts, frozenset(visible), tuple(truncated))
    return result
