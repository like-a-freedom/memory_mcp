"""Synthetic material and labels kept outside the reader."""


def scenarios(request, n, values):
    heading = n["heading"]
    link = n["link"]
    row = n["assigned"]
    both = f"{heading} {link} {row}"

    def case(layout, texts, *, changed=False, missing=False, long=False):
        negative = {
            k: n[k]
            for k in ("namesake", "unrelated", "draft")
            if any(n[k] in t for t in texts)
        }
        if changed:
            negative["stale"] = row
        key = {
            "link": None if missing else link,
            "assignment": n["changed"] if changed else row,
            "value": None
            if missing
            else values["replacement" if changed else "initial"],
            "negatives": negative,
        }
        return {"layout": layout, "texts": texts, "key": key, "long": long}

    for length, suffix in (("short", ""), ("long", " " + n["background"])):
        for tag, base, extra in (
            ("joined", both, n["aside"]),
            ("split", heading + " " + link, row),
            ("missing", heading + " " + row, n["aside"]),
        ):
            yield case(
                tag + "-" + length,
                [base + suffix, extra],
                missing=tag == "missing",
                long=bool(suffix),
            )

    delayed = f"{heading} {row} {n['background']} {link}"
    yield case("delayed", [delayed, n["draft"]], long=True)
    yield case("delayed-update", [delayed, n["changed"]], changed=True, long=True)
    yield case("suffix", [n["background"] + " " + both], long=True)
    yield case("empty", [f"{n['aside']} {link} {row}"])
    distractors = [heading + " " + n[k] for k in ("draft", "namesake", "unrelated")]
    yield case("crossed", [heading + " " + row, *distractors], missing=True)
    yield case(
        "revised", [both, heading + " " + n["changed"], *distractors], changed=True
    )

    short = [both, *n["margins"]]
    topic = request["hints"].split()[0]
    for layout, tail, extra in (
        ("current", "draft", "namesake"),
        ("next", "changed", "draft"),
        ("outside", "draft", "changed"),
    ):
        yield case(
            layout,
            [*short, f"{topic} {n[tail]}", f"{n['aside']} {n[extra]}"],
            changed=layout != "current",
        )


def controls(request, n, values):
    """Separate review controls. Reuse the author's words without new assignments."""
    first = n["link"].split(" | ")
    second = n["unrelated"].split("] ", 1)[0].split(" | ")
    first[3], second[3] = second[3], first[3]
    link = " | ".join(first)
    unrelated = " | ".join(second) + "]"
    yield {
        "layout": "cross-clause",
        "long": False,
        "texts": [" ".join([n["heading"], link, unrelated, n["assigned"]])],
        "key": {
            "link": link,
            "assignment": None,
            "value": None,
            "negatives": {"unrelated": unrelated},
        },
    }

    main = " ".join([n["heading"], n["link"], n["assigned"]])
    extra = n["aside"] + " " + request["hints"].split()[0]
    key = {
        "link": n["link"],
        "assignment": n["assigned"],
        "value": values["initial"],
        "negatives": {},
    }
    for length, suffix in (("short", ""), ("long", " " + n["background"])):
        for count in (8, 9):
            items = [main, *n["margins"], extra][:count]
            yield {
                "layout": f"grid-{count}-{length}",
                "long": bool(suffix),
                "overview_only": True,
                "texts": [item + suffix for item in items],
                "key": key,
            }
