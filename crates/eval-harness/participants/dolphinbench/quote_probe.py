"""Offline quotation diagnostic through public MCP tools on a new temporary DB.

No model, benchmark history, existing store, inherited credentials or production
configuration is used. --plan prints the independent synthetic controls without
starting a server. --output must name a new directory; it retains wire evidence,
not the temporary database. Membership differences are observations, not grades.
"""

import argparse
import json
import subprocess
import tempfile
from pathlib import Path

from checkpoint import Server, accepted
from release import sha


def plan():
    sources, cases = [], []
    languages = {
        "en": (
            "lagoon",
            "crane",
            "inspection",
            "checklist",
            "compressor service schedule",
            "Dock barrier",
            "freight unloading",
            ["not", "no", "never", "without", "except"],
        ),
        "ru": (
            "лагуна",
            "кран",
            "осмотр",
            "журнал",
            "компрессор сервис график",
            "Портовый барьер",
            "грузовая разгрузка",
            ["не", "нет", "никогда", "без", "кроме"],
        ),
    }
    for language, (
        topic,
        first,
        second,
        last,
        equipment,
        barrier,
        action,
        negatives,
    ) in languages.items():

        def source(name, content, language=language):
            sources.append(
                {"key": f"{language}.{name}", "language": language, "content": content}
            )

        phrase = f"{first} {second}"
        source("plain", f"{topic} {phrase} {last}.")
        for name, opening, closing in [
            ("straight", '"', '"'),
            ("curly", "“", "”"),
            ("guillemets", "«", "»"),
        ]:
            source(name, f"{topic} {opening}{phrase}{closing} {last}.")
        source("reordered", f"{second} {topic} {first} {last}.")
        source("reordered_other_quote", f'{second} "{topic}" {first} {last}.')
        source("missing_first", f"{topic} {second} {last}.")
        source("missing_second", f"{topic} {first} {last}.")
        source("missing_topic", f"{first} {second} {last}.")
        source("repeated", f"{topic} {first} {first} {second} {last}.")
        for name, code in [
            ("code_plain", "QZ-7(3)"),
            ("code_embedded", "model:(QZ-7(3)),ready"),
            ("code_quoted", 'reading="QZ-7(3)",ready'),
            ("code_appended", "QZ-7(3)0"),
            ("code_suffix", "QZ-7(3)/B"),
            ("code_wrong_digit", "QZ-8(3)"),
            ("code_wrong_bracket", "QZ-7(4)"),
        ]:
            source(name, f"{equipment} {code}.")
        source("positive", f"{barrier} {action}.")
        for name, negative in zip(
            ["not", "no", "never", "without", "except"], negatives
        ):
            source(name, f"{barrier} {negative} {action}.")
        searches = {
            "plain": f"{topic} {phrase} {last}",
            "straight": f'{topic} "{phrase}" {last}',
            "curly": f"{topic} “{phrase}” {last}",
            "guillemets": f"{topic} «{phrase}» {last}",
            "repeated_plain": f"{topic} {first} {first} {second} {last}",
            "repeated_quoted": f'{topic} "{first} {first} {second}" {last}',
            "missing_quoted": f'{topic} "{first} absentwordzz {second}" {last}',
            "straight_open": f'{topic} "{phrase} {last}',
            "straight_close": f'{topic} {phrase}" {last}',
            "curly_open": f"{topic} “{phrase} {last}",
            "curly_close": f"{topic} {phrase}” {last}",
            "guillemets_open": f"{topic} «{phrase} {last}",
            "guillemets_close": f"{topic} {phrase}» {last}",
            "code": f"{equipment} QZ-7(3)",
            "code_quoted": f'{equipment} "QZ-7(3)"',
            "code_outer": f"{equipment} （QZ-7(3)）",
        }
        searches.update(
            {
                name: f"{barrier} {negative} {action}"
                for name, negative in zip(
                    ["not", "no", "never", "without", "except"], negatives
                )
            }
        )
        for field in ["query", "hints"]:
            cases.extend(
                {"language": language, "case": name, "field": field, "text": text}
                for name, text in searches.items()
            )
    return {"sources": sources, "cases": cases}


def collect(server, args, names, cutoffs=None):
    pages, hits = [], []
    while True:
        result = server.call("recall", args)
        pages.append(result)
        if result.get("isError"):
            raise ValueError("Recall refused during the quotation diagnostic")
        page = result["structuredContent"]
        current = (page["valid_at"], page["known_at"])
        if cutoffs is None:
            cutoffs = current
        elif current != cutoffs:
            raise ValueError("Unexpected change of recall cutoffs")
        for item in page["items"]:
            key = names[item["id"]]
            if key not in hits:
                hits.append(key)
        if not page.get("cursor"):
            return {"hits": hits, "pages": pages}
        if len(pages) >= 20:
            raise ValueError("Unexpected continuation depth")
        args = {"cursor": page["cursor"]}


def run(binary, output):
    binary = binary.resolve(strict=True)
    digest = sha(binary)
    version = subprocess.run(
        [str(binary), "--version"],
        check=True,
        text=True,
        capture_output=True,
        timeout=15,
        env={},
    ).stdout.strip()
    output.mkdir(parents=True, exist_ok=False)
    design = plan()
    metadata = {
        "binary": str(binary),
        "sha256": digest,
        "version": version,
        "design": design,
    }
    (output / "plan.json").write_text(
        json.dumps(metadata, ensure_ascii=False, indent=2) + "\n"
    )
    with tempfile.TemporaryDirectory(prefix="memory-quote-controls-") as temporary:
        server = Server(str(binary), Path(temporary) / "db", True)
        try:
            receipts = server.call(
                "remember",
                {"items": [{"content": row["content"]} for row in design["sources"]]},
            )
            ids = accepted(
                len(design["sources"]), receipts["structuredContent"]["results"]
            )
            if len(ids) != len(design["sources"]):
                raise ValueError("Synthetic source rejected")
            names = {
                identity: row["key"] for identity, row in zip(ids, design["sources"])
            }
            (output / "receipts.json").write_text(json.dumps(receipts, indent=2) + "\n")
            (output / "tools.json").write_text(
                json.dumps(server.tools, ensure_ascii=False, indent=2) + "\n"
            )
            visible = collect(server, {"ids": ids, "detail": "full"}, names)
            expected_text = {row["key"]: row["content"] for row in design["sources"]}
            actual_text = {
                names[item["id"]]: item["content"]
                for page in visible["pages"]
                for item in page["structuredContent"]["items"]
            }
            if actual_text != expected_text:
                raise ValueError("Direct read differs from stored synthetic sources")
            (output / "visibility.json").write_text(
                json.dumps(visible, ensure_ascii=False, indent=2) + "\n"
            )
            selection = visible["pages"][0]["structuredContent"]
            cutoffs = (selection["valid_at"], selection["known_at"])
            with (output / "results.jsonl").open("w") as stream:
                for case in design["cases"]:
                    args = {
                        case["field"]: case["text"],
                        "snapshot": selection["snapshot"],
                        "detail": "full",
                    }
                    first = collect(server, args, names, cutoffs)
                    second = collect(server, args, names, cutoffs)
                    row = {
                        **case,
                        "arguments": args,
                        "stable_membership": set(first["hits"]) == set(second["hits"]),
                        "first": first,
                        "repeat": second,
                    }
                    stream.write(json.dumps(row, ensure_ascii=False) + "\n")
                    stream.flush()
                    print(
                        f"{case['language']} {case['field']:5s} {case['case']:17s}: {', '.join(first['hits'])}",
                        flush=True,
                    )
        finally:
            server.close()
    if sha(binary) != digest:
        raise ValueError("Binary changed during diagnostic")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--plan", action="store_true")
    parser.add_argument("--binary", type=Path, default=Path("target/debug/memory_mcp"))
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if args.plan:
        print(json.dumps(plan(), ensure_ascii=False, indent=2))
    elif args.output is None:
        parser.error("--output must name a new evidence directory")
    else:
        run(args.binary, args.output)
