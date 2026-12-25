"""Check the dashboards against the recording rules.

A panel that names a recorded series which does not exist renders empty, and an
empty panel is indistinguishable from a subsystem that is off: the reader sees
"no failures" when the truth is "this was never measured". Nothing in Grafana
reports the difference, and a dashboard is exactly where that mistake survives
longest — it is a file nobody re-reads.

So the check is mechanical: every `memory:*` identifier a panel reads must be
something `recording_rules.yml` records, or a raw `memory_*` metric the crate
exports. Anything else is a typo, a rule that was renamed, or a panel left
behind after its rule was deleted.

Run:

    python3 observability/check_dashboards.py
"""

import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile
from dataclasses import dataclass

import yaml

ROOT = pathlib.Path(__file__).resolve().parents[1]
RULES = ROOT / "observability/recording_rules.yml"
DASHBOARDS = ROOT / "observability/dashboards"
EXTERNAL_METRICS = ROOT / "observability/external_metrics.yml"


@dataclass(frozen=True)
class MetricSpec:
    exporter: str
    required_matchers: dict[str, str]
    allowed_matchers: dict[str, frozenset[str]]


@dataclass(frozen=True)
class ExternalMetricContract:
    metrics: dict[str, MetricSpec]


EXTERNAL_METRIC_NAME = re.compile(r"\b(?:container_memory_[a-zA-Z0-9_]+|node_memory_[a-zA-Z0-9_]+)")
EXTERNAL_MATCHER = re.compile(
    r'\s*([a-zA-Z_][a-zA-Z0-9_]*)\s*(=|!=|=~|!~)\s*("(?:[^"\\\\]|\\\\.)*")'
)
EXTERNAL_NAME_SELECTOR = re.compile(r'__name__\s*(=|!=|=~|!~)\s*("(?:[^"\\\\]|\\\\.)*")')
ZERO_VECTOR_FALLBACK = re.compile(r"\bor\s+vector\s*\(\s*0(?:\.0+)?\s*\)", re.IGNORECASE)
LEGEND_LABEL = re.compile(r"\s*(?:\$labels\.)?([a-zA-Z_][a-zA-Z0-9_]*)\s*")
IDENTIFYING_EXTERNAL_LABELS = frozenset(
    {
        "cluster",
        "container",
        "container_id",
        "container_name",
        "host",
        "hostname",
        "id",
        "instance",
        "machine",
        "machine_id",
        "name",
        "namespace",
        "node",
        "node_name",
        "pod",
        "pod_name",
        "tenant",
        "tenant_id",
    }
)


def load_external_metric_contract(
    path: pathlib.Path = EXTERNAL_METRICS,
) -> ExternalMetricContract | None:
    if not path.is_file():
        return None

    document = yaml.safe_load(path.read_text())
    if (
        not isinstance(document, dict)
        or set(document) != {"metrics"}
        or not isinstance(document["metrics"], list)
        or not document["metrics"]
    ):
        raise ValueError("external metric contract has an invalid schema")

    metrics: dict[str, MetricSpec] = {}
    for entry in document["metrics"]:
        if not isinstance(entry, dict) or set(entry) != {
            "name",
            "exporter",
            "required_matchers",
            "allowed_matchers",
        }:
            raise ValueError("external metric contract has an invalid schema")

        name = entry["name"]
        exporter = entry["exporter"]
        required_matchers = entry["required_matchers"]
        allowed_matchers = entry["allowed_matchers"]
        expected_exporter = None
        if isinstance(name, str):
            if name.startswith("container_memory_"):
                expected_exporter = "cadvisor"
            elif name.startswith("node_memory_"):
                expected_exporter = "node_exporter"
        if (
            not isinstance(name, str)
            or EXTERNAL_METRIC_NAME.fullmatch(name) is None
            or expected_exporter is None
            or exporter != expected_exporter
            or name in metrics
            or not isinstance(required_matchers, dict)
            or not required_matchers
            or not isinstance(allowed_matchers, dict)
        ):
            raise ValueError("external metric contract has an invalid schema")

        normalized_allowed: dict[str, frozenset[str]] = {}
        for label, values in allowed_matchers.items():
            if (
                not isinstance(label, str)
                or re.fullmatch(r"[a-zA-Z_][a-zA-Z0-9_]*", label) is None
                or label in IDENTIFYING_EXTERNAL_LABELS
                or not isinstance(values, (list, set))
                or not values
                or any(not isinstance(value, str) or not value for value in values)
            ):
                raise ValueError("external metric contract has an invalid selector")
            normalized_allowed[label] = frozenset(values)

        if any(
            not isinstance(label, str)
            or not isinstance(value, str)
            or label not in normalized_allowed
            or value not in normalized_allowed[label]
            for label, value in required_matchers.items()
        ):
            raise ValueError("external metric contract has an invalid selector")

        metrics[name] = MetricSpec(
            exporter=exporter,
            required_matchers=required_matchers,
            allowed_matchers=normalized_allowed,
        )

    return ExternalMetricContract(metrics=metrics)


sys.path.insert(0, str(ROOT / "observability"))
from check_rules import (
    bounded_vocabulary,
    exported_families,
    strip_strings,
    unknown_label_values,
)


def recorded_series() -> set[str]:
    document = yaml.safe_load(RULES.read_text())
    return {rule["record"] for group in document["groups"] for rule in group["rules"]}


def panel_expressions(panel: dict) -> list[str]:
    """Every PromQL expression on a panel, including inside collapsed rows."""
    if isinstance(panel.get("panels"), list):
        return [expr for child in panel["panels"] for expr in panel_expressions(child)]
    return [target.get("expr", "") for target in panel.get("targets", [])]


def panel_titles(panel: dict) -> list[tuple[str, str]]:
    """(title, expr) for this panel and any nested ones, for a failure message."""
    if isinstance(panel.get("panels"), list):
        return [pair for child in panel["panels"] for pair in panel_titles(child)]
    return [
        (panel.get("title", "<untitled>"), target.get("expr", ""))
        for target in panel.get("targets", [])
    ]


def _external_selector(
    expr: str, start: int
) -> tuple[dict[str, tuple[str, str]] | None, str | None]:
    selector = re.match(r"\s*\{([^{}]*)\}", expr[start:])
    if selector is None:
        return None, "external metric requires a literal selector"

    body = selector.group(1)
    matchers: dict[str, tuple[str, str]] = {}
    cursor = 0
    while cursor < len(body):
        matcher = EXTERNAL_MATCHER.match(body, cursor)
        if matcher is None:
            return None, "external metric selector has unsupported syntax"
        label, operator, quoted_value = matcher.groups()
        try:
            value = json.loads(quoted_value)
        except json.JSONDecodeError:
            return None, "external metric selector has an invalid string value"
        if label in matchers:
            return None, f"external metric selector repeats matcher `{label}`"
        matchers[label] = (operator, value)
        cursor = matcher.end()
        if cursor < len(body):
            if body[cursor] != ",":
                return None, "external metric selector requires comma-separated matchers"
            cursor += 1
            if cursor == len(body):
                return None, "external metric selector has unsupported syntax"
    return matchers, None


def validate_external_expression(expr: str, contract: ExternalMetricContract | None) -> list[str]:
    errors = []
    for name_match in EXTERNAL_NAME_SELECTOR.finditer(expr):
        operator, quoted_name = name_match.groups()
        try:
            selected_name = json.loads(quoted_name)
        except json.JSONDecodeError:
            continue
        if (
            operator != "="
            or "container_memory_" in selected_name
            or "node_memory_" in selected_name
        ):
            errors.append("external metric family selector via `__name__` is unsupported")

    scanned = strip_strings(expr)
    has_zero_fallback = ZERO_VECTOR_FALLBACK.search(scanned) is not None
    for match in EXTERNAL_METRIC_NAME.finditer(scanned):
        metric_name = match.group(0)
        if has_zero_fallback:
            errors.append(f"{metric_name}: external metric query must not add a zero fallback")
        if contract is None or metric_name not in contract.metrics:
            errors.append(f"unverified external metric family `{metric_name}`")
            continue

        matchers, parse_error = _external_selector(expr, match.end())
        if parse_error is not None:
            errors.append(f"{metric_name}: {parse_error}")
            continue
        spec = contract.metrics[metric_name]
        assert matchers is not None
        for label, expected_value in spec.required_matchers.items():
            actual_matcher = matchers.get(label)
            if actual_matcher is None:
                errors.append(f"{metric_name}: missing required matcher `{label}`")
            elif (
                actual_matcher[0] == "="
                and actual_matcher[1] != expected_value
                and actual_matcher[1] in spec.allowed_matchers.get(label, frozenset())
            ):
                errors.append(
                    f'{metric_name}: required matcher `{label}` must equal "{expected_value}"'
                )
        for label, (operator, value) in matchers.items():
            if label in IDENTIFYING_EXTERNAL_LABELS:
                errors.append(f"{metric_name}: identifying selector label `{label}` is forbidden")
                continue
            if operator != "=":
                errors.append(f"{metric_name}: external selector requires exact equality")
            allowed_values = spec.allowed_matchers.get(label)
            if allowed_values is None:
                errors.append(f"{metric_name}: unverified selector label `{label}`")
            elif value not in allowed_values:
                errors.append(f"{metric_name}: unverified selector value for `{label}`")
    return errors


def _panel_targets(panel: dict):
    if isinstance(panel.get("panels"), list):
        for child in panel["panels"]:
            yield from _panel_targets(child)
    else:
        yield from panel.get("targets", [])


def validate_dashboard_external_metrics(
    document: dict, contract: ExternalMetricContract | None
) -> list[str]:
    errors = []
    for panel in document.get("panels", []):
        for target in _panel_targets(panel):
            expr = target.get("expr", "")
            errors.extend(validate_external_expression(expr, contract))
            metric_names = {
                match.group(0) for match in EXTERNAL_METRIC_NAME.finditer(strip_strings(expr))
            }
            if not metric_names:
                continue

            legend_format = target.get("legendFormat", "")
            for template in re.findall(r"\{\{(.*?)\}\}", legend_format):
                label_match = LEGEND_LABEL.fullmatch(template)
                if label_match is None:
                    errors.extend(
                        f"{name}: unsupported external legend template"
                        for name in sorted(metric_names)
                    )
                    continue
                label = label_match.group(1)
                for name in sorted(metric_names):
                    if label in IDENTIFYING_EXTERNAL_LABELS:
                        errors.append(f"{name}: identifying legend label `{label}` is forbidden")
                    elif (
                        contract is None
                        or name not in contract.metrics
                        or label not in contract.metrics[name].allowed_matchers
                    ):
                        errors.append(f"{name}: unverified legend label `{label}`")
    return errors


def check_ref_ids(path: pathlib.Path, panel: dict, failures: list[str]) -> None:
    """Every query on a panel needs its own RefId, rows included.

    Grafana keys query results, query status and per-query transformations by
    RefId, so two queries called `A` collide: the query editor reports on one
    of them and a query inspector cannot tell them apart.
    """
    if isinstance(panel.get("panels"), list):
        for child in panel["panels"]:
            check_ref_ids(path, child, failures)
        return
    ref_ids = [target.get("refId") for target in panel.get("targets", [])]
    if not ref_ids or not all(ref_ids):
        failures.append(f"{path.name} / {panel.get('title')}: missing target or RefId")
        return
    shared = sorted({ref_id for ref_id in ref_ids if ref_ids.count(ref_id) > 1})
    if shared:
        failures.append(
            f"{path.name} / {panel.get('title', '<untitled>')}: queries share "
            f"RefId {shared} ({ref_ids})"
        )


def check_layout(path: pathlib.Path, document: dict, failures: list[str]) -> None:
    """Check Grafana classic layout, including the two row representations."""
    panels = document["panels"]
    if not panels or panels[0]["type"] != "row" or panels[0].get("collapsed", True):
        failures.append(f"{path.name}: missing expanded overview")
        return
    ids = set()
    y = 0
    i = 0
    while i < len(panels):
        row = panels[i]
        i += 1
        if row["type"] != "row":
            failures.append(f"{path.name}: ungrouped panel {row['title']}")
            continue
        if row["gridPos"] != {"x": 0, "y": y, "w": 24, "h": 1}:
            failures.append(f"{path.name}: misplaced row {row['title']}")
        y += 1
        collapsed = row["collapsed"]
        children = list(row.get("panels", []))
        if not collapsed:
            if children:
                failures.append(f"{path.name}: expanded row must use sibling panels")
            while i < len(panels) and panels[i]["type"] != "row":
                children.append(panels[i])
                i += 1
        if not children:
            failures.append(f"{path.name}: empty row {row['title']}")
        cells = set()
        bottom = y
        for panel in [row, *children]:
            label = f"{path.name} / {panel['title']}"
            pid = panel.get("id", 0)
            if pid <= 0 or pid in ids:
                failures.append(f"{label}: invalid or duplicate ID {pid}")
            ids.add(pid)
            if panel is row:
                continue
            if panel["type"] == "row":
                failures.append(f"{label}: nested row")
            g = panel["gridPos"]
            x, top, w, h = (g[key] for key in ("x", "y", "w", "h"))
            if x < 0 or top < y or w <= 0 or h <= 0 or x + w > 24:
                failures.append(f"{label}: outside the row")
            if collapsed and top != y:
                failures.append(f"{label}: collapsed detail must occupy one band")
            occupied = {(col, line) for col in range(x, x + w) for line in range(top, top + h)}
            if cells & occupied:
                failures.append(f"{label}: overlapping panels")
            cells.update(occupied)
            bottom = max(bottom, top + h)
            instant = panel["type"] in ("stat", "bargauge", "table")
            options = panel.get("options", {})
            if panel["type"] == "bargauge" and options.get("namePlacement") == "top":
                if options.get("sizing") != "manual" or options.get("minVizHeight", 0) < 34:
                    failures.append(f"{label}: stacked gauge labels can clip values")
            if panel["type"] == "table" and h < 9:
                failures.append(f"{label}: eight compact rows need nine grid units")
            for target in panel.get("targets", []):
                if target.get("instant") != instant or target.get("range") != (not instant):
                    failures.append(f"{label}: expected {'instant' if instant else 'range'} query")
                if not instant and "topk(" in target["expr"]:
                    failures.append(f"{label}: range topk does not bound series count")
        if not collapsed:
            y = bottom


def check_promql(promtool: str, expressions: list[str]) -> None:
    """Parse the actual shipped queries as temporary rules, without storing data."""
    rules = [
        {
            "record": f"dashboard:query_{i}",
            "expr": expr.replace("${instance:regex}", ".+").replace("$__range", "24h"),
        }
        for i, expr in enumerate(expressions)
    ]
    # JSON is a YAML subset. stdin avoids touching the checkout or relying
    # on a temporary directory shared with a containerized promtool.
    subprocess.run(
        [promtool, "check", "rules"],
        check=True,
        timeout=7,
        text=True,
        input=json.dumps({"groups": [{"name": "dashboards", "rules": rules}]}),
    )


# Families the crate records and deliberately does not chart, each with the
# reason. A list rather than a heuristic: every entry is a decision somebody
# made, and it has to be re-made when the family changes.
_STDIO_ONLY = (
    "recorded by the stdio-only filesystem watcher; the artifacts in this "
    "directory describe the HTTP profile, which refuses MEMORY_INGESTION_INBOX "
    "at startup and never wires a watcher, so a panel of it would be empty in "
    "every deployment it is deployed to"
)
UNREAD_BY_DECISION = {
    # Filesystem ingestion is the stdio-only path. `MEMORY_INGESTION_INBOX` is
    # refused at startup in the HTTP profile, and the HTTP binary never wires a
    # watcher, so a panel or rule over `memory_fs_watch_*` is empty in every
    # deployment these artifacts describe. The families stay in `DESCRIPTIONS`
    # because a stdio build still records them for an operator who brings their
    # own Prometheus — deleting the vocabulary would make the exporter describe
    # a family the code records.
    #
    # `queue_depth` carries a second reason, independent of the profile: it is set
    # once at startup from a recovery pass and never updated, so it is a snapshot
    # of what was queued when the process started. Charting it draws that snapshot
    # as if it were a backlog.
    "memory_fs_watch_revisions_total": _STDIO_ONLY,
    "memory_fs_watch_retries_total": _STDIO_ONLY,
    "memory_fs_watch_revision_duration_seconds": _STDIO_ONLY,
    "memory_fs_watch_scan_files_total": _STDIO_ONLY,
    "memory_fs_watch_inflight": _STDIO_ONLY,
    "memory_fs_watch_degraded": _STDIO_ONLY,
    "memory_fs_watch_queue_depth": (
        _STDIO_ONLY + " It is also set once at startup from a recovery pass and never "
        "updated again, so a panel of it would draw a snapshot as if it were a "
        "queue"
    ),
}


def families_with_no_reader(recorded: set[str], families: set[str]) -> list[str]:
    """Recorded families that no rule and no panel reads.

    A metric nobody reads is not documentation, it is cost: it is scraped on
    every request, stored, and never looked at. The failure is silent in both
    directions — the exposition carries the series and the dashboard looks
    complete — so it is worth a check rather than a reviewer's memory.

    A name that is a strict prefix of another family is not a family: `job` in a
    test's own string literal, or a prefix used to match a whole group of them.
    Those are excluded here rather than allow-listed, because a prefix that
    happens to equal a real family name is vanishingly unlikely and an
    allow-list is something nobody re-reads.
    """
    charted = _charted_names(recorded, families)
    prefix_of_a_family = {
        name
        for name in families
        if any(other != name and other.startswith(name) for other in families)
    }
    unread = [
        family
        for family in sorted(families)
        if family not in charted and family not in prefix_of_a_family
    ]
    return [
        f"{family} — {UNREAD_BY_DECISION[family]}" if family in UNREAD_BY_DECISION else family
        for family in unread
    ]


# Suffixes the exporter appends to a summary's series. A rule that reads
# `…_sum` or `…_count` is reading the family, and a word-boundary match on the
# bare name would call it unreadable — which is how `memory_claim_candidates_
# considered` looked like an orphan while a rule stood right there dividing its
# `_sum` by its `_count`.
DERIVED = ("_sum", "_count", "_bucket")


def _charted_names(recorded: set[str], families: set[str]) -> set[str]:
    """Every family a recording rule or a panel expression reads.

    Read as the identifiers the expressions actually contain, then mapped back
    to families through the derived suffixes, rather than matched by name: the
    bare name of a summary family does not appear in the very expressions that
    read it.
    """
    text = RULES.read_text()
    for path in sorted(DASHBOARDS.glob("*.json")):
        document = json.loads(path.read_text())
        for panel in document["panels"]:
            text += "\n" + "\n".join(panel_expressions(panel))
    mentioned = set(re.findall(r"\b(memory_[a-z0-9_]+)", strip_strings(text)))
    read = set(mentioned)
    for name in mentioned:
        for suffix in DERIVED:
            if name.endswith(suffix) and name[: -len(suffix)] in families | recorded:
                read.add(name[: -len(suffix)])
    return read


def check_provisioning(failures: list[str]) -> None:
    """A stale var-datasource URL must not redirect a provisioned query."""
    uid = "fixture-vm"
    expected = {"type": "prometheus", "uid": uid}
    with tempfile.TemporaryDirectory() as output:
        subprocess.run(
            [sys.executable, str(DASHBOARDS.parent / "build_dashboards.py"),
             "--datasource-uid", uid, "--output-dir", output],
            check=True,
        )
        for name in ("product.json", "technical.json"):
            doc = json.loads((pathlib.Path(output) / name).read_text())
            variables = doc["templating"]["list"]
            if [v["name"] for v in variables] != ["instance"] or variables[0]["datasource"] != expected:
                failures.append(f"{name}: instance lookup must use the provisioned source")
            for row in doc["panels"]:
                for panel in row.get("panels", [row]):
                    if panel.get("targets") and any(
                        item.get("datasource") != expected for item in [panel, *panel["targets"]]
                    ):
                        failures.append(f"{name}: unbound panel {panel['title']}")


def main() -> int:
    try:
        external_contract = load_external_metric_contract()
    except (OSError, UnicodeError, ValueError, yaml.YAMLError):
        print("FAIL external metric contract is invalid or unreadable")
        return 1

    recorded = recorded_series()
    families = exported_families()
    declared = bounded_vocabulary()
    known = recorded | families

    failures: list[str] = []
    expressions = []
    check_provisioning(failures)

    for path in sorted(DASHBOARDS.glob("*.json")):
        document = json.loads(path.read_text())
        for error in validate_dashboard_external_metrics(document, external_contract):
            failures.append(f"{path.name}: {error}")
        check_layout(path, document, failures)
        for panel in document["panels"]:
            check_ref_ids(path, panel, failures)
        for panel in document["panels"]:
            for title, expr in panel_titles(panel):
                if not expr:
                    continue
                expressions.append(expr)
                # Quoted strings are label values, not series: a panel that
                # filters `up{job="memory_mcp"}` must not be read as naming a
                # metric called `memory_mcp`.
                scanned = strip_strings(expr)
                for name in re.findall(r"\b(memory:[a-z0-9_:]+)", scanned):
                    if name not in known:
                        failures.append(
                            f"{path.name} / {title}: reads `{name}`, which is "
                            f"neither a recorded series nor an exported metric"
                        )
                for metric in re.findall(r"\b(memory_[a-z0-9_]+)", scanned):
                    base = metric
                    for suffix in ("_sum", "_count"):
                        if metric.endswith(suffix) and metric[: -len(suffix)] in known:
                            base = metric[: -len(suffix)]
                            break
                    if base not in known:
                        failures.append(
                            f"{path.name} / {title}: reads `{metric}`, which is "
                            f"neither a recorded series nor an exported metric"
                        )
                # A filter on a label value the crate cannot emit matches
                # nothing, so the panel renders empty — indistinguishable from
                # a subsystem that is off, which is the failure this whole file
                # exists to catch.
                for value in unknown_label_values(expr, declared):
                    failures.append(
                        f"{path.name} / {title}: filters on `{value}`, which "
                        f"the crate cannot emit, so this panel can only render "
                        f"empty"
                    )

    if tool := os.environ.get("PROMTOOL"):
        check_promql(tool, expressions)
    for orphan in families_with_no_reader(recorded, families):
        family = orphan.split(" — ")[0]
        if family in UNREAD_BY_DECISION:
            continue
        failures.append(
            f"the crate exports `{family}` and nothing reads it: no recording "
            f"rule, no panel. A metric nobody reads is scraped and stored "
            f"forever without informing anyone — either chart it, or record it "
            f"in UNREAD_BY_DECISION with the reason it is left unread"
        )
    print(f"{len(recorded)} recorded series, {len(families)} exported families")
    print(f"{len(expressions)} panel expressions checked")
    for failure in failures:
        print(f"  FAIL {failure}")
    if failures:
        return 1
    print(
        "  every panel reads a series that exists, rows fit the dashboard grid, "
        "collapsed rows use one band, and every query has its own RefId"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
