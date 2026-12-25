"""Generate the Grafana classic JSON dashboards for the HTTP deployment.

Use raw samples so a vmagent-only installation works without a rule evaluator.
Each row has an explicit ID range. Keep existing panel IDs when moving panels:
alerts and bookmarks use them. Rebuild with python3 observability/build_dashboards.py.
"""

import argparse
import json
import pathlib
import re

OUT = pathlib.Path(__file__).resolve().parent / "dashboards"
DS = {"type": "prometheus", "uid": "${datasource}"}
SCOPE = 'job="memory_mcp",instance=~"${instance:regex}"'
MCP = 'route=~"(.*/)?mcp"'
ELIGIBLE = MCP + ',outcome=~"2xx|3xx|5xx"'
RANGE = "$__range"
P95 = 'quantile="0.95"'
COUNT = "Estimated increase during the selected range. "
TAIL = "Highest five-minute summary across matching series. Gaps mean no positive observation. "
SAMPLED = "Sampled at scrape time. Brief peaks between scrapes may be missed. "
AGENT = "agent_calls_total"
PAGES = "agent_recall_pages_total"
RESULTS = "agent_results_total"
REQUESTS = "http_requests_total"


def metric(name, match=""):
    family = "up" if name == "up" else "memory_" + name
    return family + "{" + SCOPE + ("," + match if match else "") + "}"


def aggregate(op, expr, by=""):
    return f"{op} by ({by}) ({expr})" if by else f"{op}({expr})"


def events(name, match="", by="", window=RANGE):
    # Detect resets per process before dropping instance and other labels.
    return aggregate("sum", f"increase({metric(name, match)}[{window}])", by)


def peak(name, match="", by=""):
    return aggregate("max", f"max_over_time({metric(name, match)}[{RANGE}])", by)


def tail(name, match="", by=""):
    series = metric(name, P95 + ("," + match if match else ""))
    return aggregate("max", series + " > 0", by)


def ratio(num, den):
    # Do not turn no denominator, idle traffic or a missing family into 0%.
    return f"({num}) / ({den} > 0)"


def subset(part, total):
    # Older builds create sparse event counters on demand. Only supply a
    # zero for an unobserved subset when its parent is actually measured.
    return f"({part} or (0 * {total}))"


def ranked(expr, limit=6):
    # Instant only. topk on a range can return a different set at each step.
    return f"sort_desc(topk({limit}, {expr}))"


def panel(pid, kind, title, description, series, unit, decimals=None):
    instant = kind != "timeseries"
    fields = {
        "unit": unit,
        "min": 0,
        "noValue": "No data",
        "color": {"mode": "fixed", "fixedColor": "text"},
    }
    if decimals is not None:
        fields["decimals"] = decimals
    if unit == "percentunit":
        fields["max"] = 1
    return {
        "id": pid,
        "title": title,
        "type": kind,
        "description": description,
        "datasource": DS,
        "fieldConfig": {"defaults": fields, "overrides": []},
        "targets": [
            {
                "refId": chr(65 + i),
                "datasource": DS,
                "editorMode": "code",
                "expr": expr,
                "legendFormat": legend,
                "instant": instant,
                "range": not instant,
                "format": "time_series",
            }
            for i, (legend, expr) in enumerate(series)
        ],
        "options": {},
    }


def stat(pid, title, expr, description, unit="short", decimals=0, *, issue=False):
    p = panel(pid, "stat", title, description, [(title, expr)], unit, decimals)
    p["options"] = {
        "reduceOptions": {"calcs": ["last"], "values": False, "fields": ""},
        "textMode": "value",
        "graphMode": "none",
        "colorMode": "value",
        "justifyMode": "center",
        "orientation": "horizontal",
        "text": {"valueSize": 38},
    }
    if issue:
        fields = p["fieldConfig"]["defaults"]
        fields["color"] = {"mode": "thresholds"}
        fields["thresholds"] = {
            "mode": "absolute",
            "steps": [{"color": "text", "value": None}, {"color": "red", "value": 0.5}],
        }
    return p


def bars(
    pid, title, series, description, unit="short", decimals=0, color="blue", *, multiline=False
):
    p = panel(pid, "bargauge", title, description, series, unit, decimals)
    p["fieldConfig"]["defaults"]["color"]["fixedColor"] = color
    p["options"] = {
        "orientation": "horizontal",
        "displayMode": "basic",
        "valueMode": "text",
        "namePlacement": "left",
        "showUnfilled": True,
        "sizing": "auto",
        "text": {"titleSize": 14, "valueSize": 18},
        "minVizHeight": 18,
        "maxVizHeight": 34,
        "reduceOptions": {"calcs": ["last"], "values": False, "fields": ""},
    }
    if multiline:
        # Grafana auto sizing can squeeze a two-line item below its text height.
        p["options"].update(namePlacement="top", sizing="manual", minVizHeight=34, maxVizHeight=48)
    return p


def ranking_table(pid, title, series, description, color="blue"):
    """Reserve one compact row per result, with a separate numeric column."""
    p = panel(pid, "table", title, description, series, "short", 0)
    p["options"] = {"showHeader": False, "cellHeight": "sm"}
    p["transformations"] = [
        {"id": "seriesToRows", "options": {}},
        {"id": "organize", "options": {"excludeByName": {"Time": True}}},
    ]
    p["fieldConfig"]["defaults"]["color"]["fixedColor"] = color
    p["fieldConfig"]["overrides"] = [{
        "matcher": {"id": "byName", "options": "Value"},
        "properties": [{
            "id": "custom.cellOptions",
            "value": {"type": "gauge", "mode": "basic", "valueDisplayMode": "text"},
        }],
    }]
    return p


def trend(pid, title, series, description, unit="short", *, points=False):
    p = panel(pid, "timeseries", title, description, series, unit)
    fields = p["fieldConfig"]["defaults"]
    fields["color"] = {"mode": "palette-classic-by-name"}
    fields["custom"] = {
        "drawStyle": "line",
        "lineWidth": 2,
        "lineInterpolation": "linear",
        "fillOpacity": 6 if len(series) == 1 else 0,
        "showPoints": "always" if points else "auto",
        "pointSize": 5,
        "spanNulls": False,
        "stacking": {"mode": "none", "group": "A"},
        "axisPlacement": "auto",
        "scaleDistribution": {"type": "linear"},
    }
    for name, color in [
        ("2xx|Success|Committed|remember", "blue"),
        ("3xx|retract", "purple"),
        ("4xx", "orange"),
        ("5xx|Server error|1 hour", "red"),
        ("6 hours", "orange"),
        ("recall", "teal"),
    ]:
        if not any(
            label in name.split("|") or label in ("{{outcome}}", "{{tool}}") for label, _ in series
        ):
            continue
        p["fieldConfig"]["overrides"].append(
            {
                "matcher": {"id": "byRegexp", "options": f"/^({name})$/"},
                "properties": [{"id": "color", "value": {"mode": "fixed", "fixedColor": color}}],
            }
        )
    p["options"] = {
        "legend": {"displayMode": "list", "placement": "bottom", "showLegend": True},
        "tooltip": {"mode": "multi", "sort": "desc"},
    }
    return p


def dashboard(kind, description, sections):
    """Expanded children are siblings in Grafana classic JSON.

    Each band is a (height, panels) pair. Collapsed detail belongs to its
    row and consumes only the header until Grafana expands it.
    """
    panels = []
    y = 0
    for rid, title, *bands in sections:
        collapsed = bool(panels)
        row = {
            "type": "row",
            "id": rid,
            "title": title,
            "collapsed": collapsed,
            "gridPos": {"x": 0, "y": y, "w": 24, "h": 1},
            "panels": [],
        }
        panels.append(row)
        y += 1
        line = y
        for height, children in bands:
            x = 0
            for child in children:
                width = child.pop("width", 24 // len(children))
                child["gridPos"] = {"x": x, "y": line, "w": width, "h": height}
                (row["panels"] if collapsed else panels).append(child)
                x += width
            assert x == 24
            line += height
        if not collapsed:
            y = line
    other = "product" if kind == "technical" else "technical"
    instances = 'label_values(up{job="memory_mcp"}, instance)'
    return {
        "uid": "memory_mcp-" + kind,
        "title": "memory_mcp — " + kind,
        "description": description,
        "schemaVersion": 39,
        "version": 1,
        "tags": ["memory_mcp", kind],
        "graphTooltip": 1,
        "time": {"from": "now-24h", "to": "now"},
        "timezone": "browser",
        "refresh": "1m",
        "editable": True,
        "links": [
            {
                "type": "link",
                "title": other.capitalize() + " metrics",
                "url": f"/d/memory_mcp-{other}/memory-mcp-e28094-{other}",
                "includeVars": True,
                "keepTime": True,
                "targetBlank": False,
            }
        ],
        "templating": {
            "list": [
                {
                    "name": "datasource",
                    "label": "Data source",
                    "type": "datasource",
                    "query": "prometheus",
                    "refresh": 1,
                    "options": [],
                    "current": {},
                },
                {
                    "name": "instance",
                    "label": "Instance",
                    "type": "query",
                    "datasource": DS,
                    "definition": instances,
                    "query": {"query": instances, "refId": "instances"},
                    "refresh": 2,
                    "multi": True,
                    "includeAll": True,
                    "allValue": ".+",
                    "current": {"text": "All", "value": "$__all"},
                    "options": [],
                    "sort": 1,
                },
            ]
        },
        "panels": panels,
    }


def technical():
    up = metric("up")
    # A successful scrape scores 1, plus 1 if it contains the application
    # marker. Taking the minimum preserves the worst replica.
    marker = metric("build_info")
    status = (
        f"min((({up} == 1) + 1 and on (job, instance) {marker} == 1) or on (job, instance) {up})"
    )
    health = stat(
        101,
        "Scrape status",
        status,
        "Worst selected target at range end. Partial means a scrape succeeded without the application marker. This check does not exercise the user path.",
    )
    health["fieldConfig"]["defaults"]["mappings"] = [
        {
            "type": "value",
            "options": {
                "2": {"text": "Up", "color": "green"},
                "1": {"text": "Partial", "color": "orange"},
                "0": {"text": "Down", "color": "red"},
            },
        }
    ]
    requests = events(REQUESTS, MCP)
    failures = events(REQUESTS, MCP + ',outcome="5xx"')
    eligible = events(REQUESTS, ELIGIBLE)
    errors = events(AGENT, 'outcome="error"')

    def burn(window):
        total = events(REQUESTS, ELIGIBLE, window=window)
        errors = events(REQUESTS, MCP + ',outcome="5xx"', window=window)
        return ratio(subset(errors, total), total) + " / 0.001"

    latency = "http_request_duration_seconds"
    bad = 'outcome=~"error|degraded"'
    jobs = 'pass=~"task|provisioning|deletion_recovery|runtime_eviction|subscription_outbox|embedding_backfill"'

    def age(match):
        return (
            "time() - min by (pass) ("
            + metric("background_job_last_run_timestamp_seconds", match)
            + " > 0)"
        )

    return dashboard(
        "technical",
        "Check collection, MCP traffic, server failures, latency and pressure. Open a row to isolate the failing layer.",
        [
            (
                100,
                "Service health · selected range",
                (
                    3,
                    [
                        health,
                        stat(
                            102,
                            "MCP requests",
                            requests,
                            COUNT
                            + "All HTTP outcomes on the MCP route, including negotiation and 4xx.",
                        ),
                        stat(
                            103,
                            "MCP 5xx",
                            subset(failures, requests),
                            COUNT + "Server failures on the MCP route only.",
                            issue=True,
                        ),
                        stat(
                            104,
                            "Tool errors",
                            subset(errors, events(AGENT)),
                            COUNT
                            + "Internal and unavailable dispatch results. Refusals and task failures are separate.",
                            issue=True,
                        ),
                    ],
                ),
                (
                    7,
                    [
                        trend(
                            107,
                            "MCP responses · trailing hour",
                            [("{{outcome}}", events(REQUESTS, MCP, "outcome", "1h"))],
                            "Responses by status class. 4xx is outside the availability objective. Rolling windows overlap.",
                        ),
                        trend(
                            108,
                            "MCP latency · worst p95",
                            [
                                ("Success", tail(latency, MCP + ',outcome=~"2xx|3xx"')),
                                ("Server error", tail(latency, MCP + ',outcome="5xx"')),
                            ],
                            TAIL
                            + "Compare success and error paths separately. A slow tool can return HTTP 200.",
                            "s",
                            points=True,
                        ),
                    ],
                ),
                (
                    6,
                    [
                        dict(
                            stat(
                                105,
                                "Peak in flight",
                                peak("http_requests_inflight"),
                                SAMPLED
                                + "Highest observed concurrency on one process, all application routes except scrapes.",
                            ),
                            width=6,
                        ),
                        dict(
                            bars(
                                109,
                                "Tool calls by outcome",
                                [("{{outcome}}", ranked(events(AGENT, by="outcome") + " > 0", 6))],
                                COUNT
                                + "Six most frequent outcomes across all tools. Open Tool failures to inspect rare events.",
                            ),
                            width=9,
                        ),
                        dict(
                            bars(
                                110,
                                "Tool latency · peak p95",
                                [
                                    (
                                        "{{tool}}",
                                        ranked(
                                            peak("agent_call_duration_seconds", P95, "tool")
                                            + " > 0"
                                        ),
                                    )
                                ],
                                TAIL
                                + "Peak per tool, including refusals. Durable execution is measured separately.",
                                "s",
                                1,
                                "purple",
                            ),
                            width=9,
                        ),
                    ],
                ),
            ),
            (
                200,
                "Collection and releases",
                (
                    8,
                    [
                        trend(
                            201,
                            "Scrape failures",
                            [("Down", f"count({up}) - sum({up})")],
                            "Registered targets failing their last scrape. A vanished target is absent from both counts.",
                        ),
                        trend(
                            203,
                            "Missing app metrics",
                            [
                                (
                                    "Targets",
                                    f"sum(({up} unless on (job, instance) {marker} == 1) or 0 * {up})",
                                )
                            ],
                            "Successful scrapes without the application build marker. Check the path and metric relabeling.",
                        ),
                        trend(
                            202,
                            "Processes by build",
                            [("{{version}}", f"count by (version) ({metric('build_info')})")],
                            "Overlapping versions can explain a break in series or changes in behavior.",
                        ),
                    ],
                ),
            ),
            (
                300,
                "Availability · MCP only",
                (
                    8,
                    [
                        stat(301, "Eligible requests", eligible, COUNT + "2xx, 3xx and 5xx only."),
                        stat(
                            302,
                            "5xx share",
                            ratio(subset(failures, eligible), eligible),
                            "5xx divided by eligible requests in this range. No ratio without traffic. The 30-day objective allows 0.1%.",
                            "percentunit",
                            3,
                            issue=False,
                        ),
                        trend(
                            303,
                            "Budget burn rate",
                            [("1 hour", burn("1h")), ("6 hours", burn("6h"))],
                            "1× spends the 99.9% budget at the target rate. Compare with request counts before paging.",
                            "suffix:×",
                            points=True,
                        ),
                    ],
                ),
            ),
            (
                310,
                "MCP latency and HTTP outcomes",
                (
                    8,
                    [
                        bars(
                            311,
                            "Responses by status",
                            [("{{outcome}}", events(REQUESTS, MCP, "outcome"))],
                            COUNT + "All method categories including protocol negotiation.",
                        ),
                        bars(
                            312,
                            "Peak p95 by status",
                            [
                                (
                                    "{{outcome}}",
                                    ranked(peak(latency, MCP + "," + P95, "outcome") + " > 0"),
                                )
                            ],
                            TAIL + "Peak during the selected range. Includes client refusals.",
                            "s",
                            1,
                        ),
                    ],
                ),
            ),
            (
                400,
                "Tool failures and access",
                (
                    9,
                    [
                        trend(
                            401,
                            "Server errors · trailing hour",
                            [("{{tool}}", events(AGENT, 'outcome="error"', "tool", "1h"))],
                            "Tool-level server failures can be invisible in HTTP status. Inspect storage and request logs.",
                        ),
                        ranking_table(
                            402,
                            "Other incomplete calls",
                            [
                                (
                                    "{{outcome}}",
                                    ranked(
                                        events(AGENT, 'outcome!~"ok|accepted|error"', "outcome"), 8
                                    ),
                                )
                            ],
                            COUNT
                            + "Includes interrupted and partially rejected calls. An interruption does not establish rollback.",
                            color="orange",
                        ),
                        bars(
                            403,
                            "Denied before dispatch",
                            [("{{tool}}", events("agent_scope_denials_total", by="tool"))],
                            COUNT
                            + "Known agent tools without required grants. Excludes authentication failures.",
                            color="orange",
                        ),
                    ],
                ),
            ),
            (
                410,
                "Dispatch by tool",
                (
                    10,
                    [
                        bars(
                            411,
                            "Most frequent outcomes",
                            [
                                (
                                    "{{tool}} · {{outcome}}",
                                    ranked(events(AGENT, by="tool, outcome") + " > 0"),
                                )
                            ],
                            COUNT + "Top six tool and outcome combinations.",
                            multiline=True,
                        ),
                        trend(
                            412,
                            "Dispatch latency · worst p95",
                            [("{{tool}}", tail("agent_call_duration_seconds", by="tool"))],
                            TAIL
                            + "Includes interrupted and refused calls. Task execution after acceptance is separate.",
                            "s",
                            points=True,
                        ),
                    ],
                ),
            ),
            (
                500,
                "Remember workers",
                (
                    8,
                    [
                        trend(
                            501,
                            "Task flow · trailing hour",
                            [
                                ("New", events("agent_task_enqueued_total", window="1h")),
                                ("Terminal", events("agent_tasks_total", window="1h")),
                                (
                                    "Retries",
                                    events(
                                        "agent_task_attempts_total", 'attempt="retry"', window="1h"
                                    ),
                                ),
                            ],
                            "New durable work versus all terminal transitions. Retries reuse tasks. Counts can cross window boundaries.",
                        ),
                        bars(
                            502,
                            "Terminal states",
                            [("{{outcome}}", events("agent_tasks_total", by="outcome"))],
                            COUNT
                            + "Completed tasks can still have rejected items. Polling does not duplicate results.",
                            multiline=True,
                        ),
                        trend(
                            503,
                            "Task age · worst p95",
                            [
                                ("Dispatch", tail("agent_task_dispatch_age_seconds")),
                                ("Terminal", tail("agent_task_duration_seconds")),
                            ],
                            TAIL + "Dispatch includes retries. Undispatched work has no sample.",
                            "s",
                            points=True,
                        ),
                    ],
                ),
            ),
            (
                600,
                "Schedulers and maintenance",
                (
                    9,
                    [
                        bars(
                            601,
                            "Time since last run",
                            [("{{pass}}", ranked(age(jobs)))],
                            "Oldest reporting process per frequent pass at range end. Degraded runs advance the timestamp. Failed runs do not.",
                            "s",
                            1,
                            multiline=True,
                        ),
                        bars(
                            602,
                            "Unhealthy passes",
                            [("{{pass}}", ranked(events("background_jobs_total", bad, "pass")))],
                            COUNT + "Failed or degraded passes, ranked across all jobs.",
                            color="orange",
                            multiline=True,
                        ),
                        bars(
                            603,
                            "Slowest passes · peak p95",
                            [
                                (
                                    "{{pass}}",
                                    ranked(peak("background_job_duration_seconds", P95, "pass")),
                                )
                            ],
                            TAIL + "Top six background passes by peak duration.",
                            "s",
                            2,
                            multiline=True,
                        ),
                    ],
                ),
            ),
            (
                610,
                "Lifecycle and job activity",
                (
                    9,
                    [
                        bars(
                            604,
                            "Time since lifecycle run",
                            [("{{pass}}", age('pass=~"lifecycle_.*"'))],
                            "Oldest reporting process by job at range end. Compare with configured cadence.",
                            "s",
                            1,
                            multiline=True,
                        ),
                        bars(
                            605,
                            "Most frequent jobs",
                            [("{{pass}}", ranked(events("background_jobs_total", by="pass")))],
                            COUNT
                            + "Pass count measures scheduler activity. It cannot establish completed user work.",
                            multiline=True,
                        ),
                    ],
                ),
            ),
            (
                700,
                "Maintenance cadence and pool",
                (
                    8,
                    [
                        bars(
                            701,
                            "Scheduler decisions",
                            [
                                (
                                    "{{event}} · {{outcome}}",
                                    ranked(
                                        events("http_maintenance_events_total", by="event, outcome")
                                    ),
                                )
                            ],
                            COUNT
                            + "A skip can be normal cadence or shutdown. An execution is one scheduler action.",
                            multiline=True,
                        ),
                        trend(
                            702,
                            "Pool occupancy",
                            [
                                (label, "sum(" + metric("http_maintenance_" + name) + ")")
                                for label, name in [
                                    ("Sessions", "sessions"),
                                    ("Binding", "bindings"),
                                    ("Leases", "active_leases"),
                                ]
                            ],
                            "Sampled across selected processes. Leases and sessions can overlap.",
                        ),
                        bars(
                            703,
                            "Session churn",
                            [
                                (label, events("http_maintenance_" + key + "_total"))
                                for label, key in [
                                    ("Binds", "binds"),
                                    ("Reuse", "reuse"),
                                    ("Evictions", "evictions"),
                                ]
                            ],
                            COUNT + "Session lifecycle events.",
                            multiline=True,
                        ),
                    ],
                ),
            ),
            (
                800,
                "Runtime and registry",
                (
                    8,
                    [
                        bars(
                            801,
                            "Runtime refusals",
                            [("{{op}}", ranked(events("runtime_refusals_total", by="op")))],
                            COUNT
                            + "Top six operations refusing work. Check quota, lease and registry logs.",
                            color="orange",
                            multiline=True,
                        ),
                        bars(
                            802,
                            "Registry inconsistencies",
                            [("{{kind}}", events("http_registry_reconciliation_total", by="kind"))],
                            COUNT + "Repeated detections can concern the same namespace.",
                            color="orange",
                            multiline=True,
                        ),
                        trend(
                            803,
                            "Requests in flight",
                            [("Busiest process", f"max({metric('http_requests_inflight')})")],
                            SAMPLED
                            + "Scrapes are excluded. Compare with refusals before inferring saturation.",
                        ),
                    ],
                ),
            ),
            (
                900,
                "Sign-in and OIDC",
                (
                    8,
                    [
                        bars(
                            901,
                            "Sign-in refusals",
                            [("{{branch}}", ranked(events("auth_refusals_total", by="branch")))],
                            COUNT
                            + "Top six refusal reasons. Invite-only sign-up refusal may be intentional.",
                            color="orange",
                            multiline=True,
                        ),
                        trend(
                            902,
                            "Usable provider data",
                            [
                                (
                                    "{{component}}",
                                    f"min by (component) ({metric('oidc_provider_ready')})",
                                )
                            ],
                            "1 means usable on every reporting process, 0 means unavailable on at least one. Disabled OIDC emits no data.",
                        ),
                        bars(
                            903,
                            "Provider requests",
                            [
                                (
                                    "{{stage}} · {{outcome}}",
                                    ranked(
                                        events("oidc_provider_requests_total", by="stage, outcome")
                                    ),
                                )
                            ],
                            COUNT
                            + "Refresh failures can coexist with usable cached metadata or keys.",
                            multiline=True,
                        ),
                    ],
                ),
            ),
            *resources(),
            *pipeline(),
        ],
    )


def resources():
    def gauges(pid, title, names, description, unit="bytes"):
        return trend(
            pid,
            title,
            [(label, f"sum({metric(key)})") for label, key in names],
            "Total across selected processes. " + description,
            unit,
        )

    return [
        (
            1000,
            "Request body and limits",
            (
                8,
                [
                    trend(
                        1001,
                        "Collected body size · p95",
                        [("Worst process", tail("http_preflight_body_bytes"))],
                        TAIL
                        + "Includes malformed JSON. Excludes partial, refused and cancelled bodies.",
                        "bytes",
                        points=True,
                    ),
                    bars(
                        1002,
                        "Preflight refusals",
                        [("{{reason}}", events("http_preflight_refusals_total", by="reason"))],
                        COUNT
                        + "Capacity limits and oversized bodies. Stream read failures are excluded.",
                        color="orange",
                        multiline=True,
                    ),
                ],
            ),
        ),
        (
            1010,
            "Request reservations",
            (
                8,
                [
                    gauges(
                        1003,
                        "Reserved requests",
                        [("Collectors", "http_preflight_reserved_requests")],
                        SAMPLED,
                        "short",
                    ),
                    gauges(
                        1004,
                        "Reserved bytes",
                        [("Budget charged", "http_preflight_reserved_bytes")],
                        SAMPLED + "Reservation accounting excludes allocator overhead.",
                    ),
                ],
            ),
        ),
        (
            1100,
            "Resident runtimes and caches",
            (
                8,
                [
                    gauges(
                        1101,
                        "Resident runtimes",
                        [("Ready or draining", "http_tenant_runtime_count")],
                        "Counts runtime objects, not active users.",
                        "short",
                    ),
                    gauges(
                        1102,
                        "Cache accounting",
                        [
                            ("Context", "http_context_cache_accounted_bytes"),
                            ("Query", "http_query_cache_accounted_bytes"),
                        ],
                        "Owner estimates can overlap. Do not sum to estimate resident memory.",
                    ),
                    gauges(
                        1103,
                        "Maintenance metadata",
                        [("Metadata", "http_maintenance_metadata_bytes")],
                        "Estimated metadata held by the maintenance pool.",
                    ),
                ],
            ),
        ),
        (
            1200,
            "Background embedding",
            (
                8,
                [
                    gauges(
                        1201,
                        "Embedding tasks",
                        [
                            ("Admitted", "http_background_embedding_admitted_tasks"),
                            ("Running", "http_background_embedding_running_tasks"),
                        ],
                        "Running work is included in admitted work.",
                        "short",
                    ),
                    gauges(
                        1202,
                        "Retained bytes",
                        [("Background tasks", "http_background_embedding_retained_bytes")],
                        "Only bytes attributed to admitted background embedding work.",
                    ),
                ],
            ),
        ),
        (
            1300,
            "Allocator · Linux glibc",
            (
                8,
                [
                    gauges(
                        1301,
                        "Arena allocation",
                        [
                            ("Arena", "alloc_arena_bytes"),
                            ("In use", "alloc_in_use_bytes"),
                            ("Free", "alloc_free_bytes"),
                        ],
                        "Non-mmap arenas. Free bytes may remain resident.",
                    ),
                    gauges(
                        1302,
                        "Mappings and top chunk",
                        [
                            ("mmap", "alloc_mmap_bytes"),
                            ("Heap", "alloc_heap_bytes"),
                            ("Top chunk", "alloc_keepcost_bytes"),
                        ],
                        "Virtual heap extent, mapped allocations and main-arena top chunk have different scopes. None measures RSS.",
                    ),
                    trend(
                        1303,
                        "Arena in use",
                        [
                            (
                                "In use",
                                ratio(
                                    f"sum({metric('alloc_in_use_bytes')})",
                                    f"sum({metric('alloc_arena_bytes')})",
                                ),
                            )
                        ],
                        "Fraction of glibc non-mmap arena bytes allocated across selected processes. Excludes the separate heap mapping gauge.",
                        "percentunit",
                    ),
                ],
            ),
        ),
    ]


def pipeline():
    return [
        (
            1400,
            "HTTP routes · all endpoints",
            (
                9,
                [
                    bars(
                        1401,
                        "Busiest routes",
                        [("{{route}}", ranked(events(REQUESTS, by="route")))],
                        COUNT + "Top six routes including probes. Scrapes are excluded.",
                        multiline=True,
                    ),
                    bars(
                        1402,
                        "Failed routes",
                        [("{{route}}", ranked(events(REQUESTS, 'outcome="5xx"', "route")))],
                        COUNT + "Top six routes by 5xx count.",
                        color="orange",
                        multiline=True,
                    ),
                ],
            ),
        ),
        (
            1500,
            "Operator pipeline",
            (
                9,
                [
                    bars(
                        1501,
                        "Operations",
                        [
                            (
                                "{{operation}}",
                                ranked(events("operation_calls_total", by="operation")),
                            )
                        ],
                        COUNT + "Operator activity is separate from v3 agent dispatch.",
                        multiline=True,
                    ),
                    bars(
                        1502,
                        "Operation errors",
                        [
                            (
                                "{{operation}}",
                                ranked(
                                    events("operation_calls_total", 'outcome="error"', "operation")
                                ),
                            )
                        ],
                        COUNT + "Top six by failed operation count.",
                        color="orange",
                        multiline=True,
                    ),
                    bars(
                        1503,
                        "Slowest stages · peak p95",
                        [
                            (
                                "{{stage}}",
                                ranked(
                                    peak("pipeline_stage_duration_seconds", P95, "stage") + " > 0"
                                ),
                            )
                        ],
                        TAIL + "Ranked by stage across operations.",
                        "s",
                        2,
                        multiline=True,
                    ),
                ],
            ),
        ),
        (
            1550,
            "Operation latency and claim candidates",
            (
                8,
                [
                    bars(
                        1551,
                        "Operations · peak p95",
                        [
                            (
                                "{{operation}}",
                                ranked(
                                    peak("operation_duration_seconds", P95, "operation") + " > 0"
                                ),
                            )
                        ],
                        TAIL + "Ranked by operation for this range.",
                        "s",
                        2,
                        multiline=True,
                    ),
                    stat(
                        1552,
                        "Candidates per slot",
                        ratio(
                            events("claim_candidates_considered_sum"),
                            events("claim_candidates_considered_count"),
                        ),
                        "Mean number of candidates examined per observed slot. Idle periods contribute no samples.",
                        "short",
                        2,
                    ),
                ],
            ),
        ),
        (
            1600,
            "Claim projection",
            (
                8,
                [
                    trend(
                        1601,
                        "Projection errors · 1h",
                        [
                            (
                                "Internal",
                                events(
                                    "claim_pipeline_total", 'reason_code="internal"', window="1h"
                                ),
                            )
                        ],
                        "Internal errors in the last hour can leave claims incomplete even when facts were stored.",
                    ),
                    bars(
                        1602,
                        "Backfill attempts",
                        [("{{outcome}}", events("claim_backfill_facts_total", by="outcome"))],
                        COUNT
                        + "Attempts to ensure a projection job. Retries can revisit the same fact.",
                    ),
                    trend(
                        1603,
                        "Reconciliation · worst p95",
                        [
                            (
                                "Reconcile",
                                tail("claim_pipeline_duration_seconds", 'stage="reconcile"'),
                            )
                        ],
                        TAIL + "Reconciliation time across reported schemas and outcomes.",
                        "s",
                        points=True,
                    ),
                ],
            ),
        ),
    ]


def product():
    query = 'selector="query",signal='
    pages = events(PAGES, query + '"all"')
    evidence = events(PAGES, query + '"evidence"')
    cost = "agent_recall_payload_bytes"
    selectors = 'signal="all"'
    writes = 'tool="remember"'
    return dashboard(
        "product",
        "Follow tool use through new observations and returned evidence. Page counts measure delivery, not correctness or task success.",
        [
            (
                100,
                "Agent activity · selected range",
                (
                    3,
                    [
                        stat(
                            101,
                            "Tool calls",
                            events(AGENT),
                            COUNT
                            + "Recognized dispatches including refused and interrupted calls. Excludes grant denials before dispatch.",
                        ),
                        stat(
                            102,
                            "New writes",
                            events("agent_commits_total"),
                            COUNT
                            + "New committed observations only. Replayed receipts do not add writes.",
                        ),
                        stat(
                            103,
                            "Search pages",
                            pages,
                            COUNT
                            + "Successful first pages from query or hints. Excludes ID lookups and cursor reads.",
                        ),
                        stat(
                            104,
                            "With results",
                            ratio(subset(evidence, pages), pages),
                            "Share of search pages with at least one available item. Partial matches count. No ratio without search pages. This does not measure relevance.",
                            "percentunit",
                            1,
                        ),
                    ],
                ),
                (
                    5,
                    [
                        bars(
                            105,
                            "Calls by tool",
                            [("{{tool}}", events(AGENT, by="tool"))],
                            COUNT + "A batch counts once. An accepted task can finish later.",
                        ),
                        bars(
                            106,
                            "Remember receipts",
                            [
                                (
                                    "{{result}}",
                                    ranked(
                                        events(RESULTS, writes + ',result!="warning"', "result")
                                    ),
                                )
                            ],
                            COUNT
                            + "Item positions including replays. Warnings overlap results and are shown separately.",
                            color="purple",
                        ),
                        bars(
                            107,
                            "Search outcomes",
                            [
                                ("With results", subset(evidence, pages)),
                                ("Empty", subset(events(PAGES, query + '"empty"'), pages)),
                            ],
                            COUNT
                            + "First pages only. Results include partial matches and previews. An empty answer can be correct.",
                            color="teal",
                        ),
                    ],
                ),
                (
                    7,
                    [
                        trend(
                            108,
                            "Tool calls · trailing hour",
                            [("{{tool}}", events(AGENT, by="tool", window="1h"))],
                            "Rolling counts show bursts of use. Do not sum consecutive points.",
                        ),
                        trend(
                            109,
                            "New observations · trailing hour",
                            [("Committed", events("agent_commits_total", window="1h"))],
                            "Rolling number of new observations. Replays, warnings and rejected positions do not increase it.",
                        ),
                    ],
                ),
            ),
            (
                200,
                "Access and incomplete calls",
                (
                    9,
                    [
                        bars(
                            201,
                            "Grant denials",
                            [("{{tool}}", events("agent_scope_denials_total", by="tool"))],
                            COUNT + "Blocked before dispatch, outside the tool call total.",
                            color="orange",
                        ),
                        ranking_table(
                            202,
                            "Incomplete calls",
                            [
                                (
                                    "{{outcome}}",
                                    ranked(events(AGENT, 'outcome!~"ok|accepted"', "outcome"), 8),
                                )
                            ],
                            COUNT
                            + "Includes mixed batches, refusals, server errors and interruptions.",
                            color="orange",
                        ),
                        bars(
                            203,
                            "Browser sign-in",
                            [("Sessions issued", events("auth_signins_total"))],
                            COUNT
                            + "OIDC sessions only. Repeated sign-ins, not unique or returning users.",
                        ),
                    ],
                ),
            ),
            (
                300,
                "Remember · delivery and warnings",
                (
                    9,
                    [
                        ranking_table(
                            301,
                            "Calls by outcome",
                            [("{{outcome}}", ranked(events(AGENT, writes, "outcome"), 8))],
                            COUNT
                            + "Accepted means a task handle was returned. Reuse does not enqueue a new task.",
                        ),
                        bars(
                            302,
                            "Durable tasks",
                            [
                                ("New tasks", events("agent_task_enqueued_total")),
                                ("{{outcome}}", events("agent_tasks_total", by="outcome")),
                            ],
                            COUNT
                            + "New and terminal events can belong to different cohorts. Do not subtract to infer backlog.",
                            multiline=True,
                        ),
                        stat(
                            303,
                            "Item warnings",
                            events(RESULTS, writes + ',result="warning"'),
                            COUNT
                            + "A warning can accompany a stored item. It is not another receipt.",
                        ),
                    ],
                ),
            ),
            (
                400,
                "Recall · evidence and cost",
                (
                    8,
                    [
                        bars(
                            401,
                            "Pages by selector",
                            [("{{selector}}", events(PAGES, selectors, "selector"))],
                            COUNT
                            + "Query includes hints. Cursor counts fetched continuations, regardless of original selector.",
                        ),
                        bars(
                            402,
                            "Pages with evidence",
                            [
                                (
                                    "{{selector}}",
                                    ratio(
                                        subset(
                                            events(PAGES, 'signal="evidence"', "selector"),
                                            events(PAGES, selectors, "selector"),
                                        ),
                                        events(PAGES, selectors, "selector"),
                                    ),
                                )
                            ],
                            "Each selector uses its own successful page count as denominator. No ratio for idle selectors.",
                            "percentunit",
                            1,
                            "teal",
                            multiline=True,
                        ),
                        bars(
                            403,
                            "Mean response size",
                            [
                                (
                                    "{{selector}}",
                                    ratio(
                                        events(cost + "_sum", by="selector"),
                                        events(cost + "_count", by="selector"),
                                    ),
                                )
                            ],
                            "Total bytes divided by page count for each selector. JSON payload only, excluding protocol framing.",
                            "bytes",
                            1,
                        ),
                    ],
                ),
            ),
            (
                450,
                "Recall · search mode and result limits",
                (
                    7,
                    [
                        bars(
                            451,
                            "Search mode and matches",
                            [
                                ("Hint search", events(PAGES, query + '"search_hints"')),
                                (
                                    "Partial matches only",
                                    events(PAGES, query + '"partial_matches_only"'),
                                ),
                            ],
                            COUNT
                            + "Hints are approximate clues. Partial matches only means that no item matched all criteria. These flags can overlap.",
                            multiline=True,
                        ),
                        bars(
                            452,
                            "Result limits",
                            [
                                ("Previews", events(PAGES, query + '"source_preview"')),
                                ("Selection capped", events(PAGES, query + '"selection_limit"')),
                                ("Truncated", events(PAGES, query + '"truncated"')),
                            ],
                            COUNT
                            + "A preview can be followed by an ID lookup. A capped selection omits additional eligible sources.",
                            multiline=True,
                        ),
                    ],
                ),
            ),
            (
                500,
                "Recall · limits and continuation",
                (
                    8,
                    [
                        bars(
                            501,
                            "Other coverage limits",
                            [
                                (
                                    "{{signal}}",
                                    ranked(
                                        events(
                                            PAGES,
                                            'selector="query",signal!~"all|empty|evidence|unavailable|has_more|conflict|source_preview|selection_limit|truncated|search_hints|partial_matches_only"',
                                            "signal",
                                        )
                                    ),
                                )
                            ],
                            COUNT
                            + "Top six flags on query pages. Several limits can apply to one page.",
                            color="orange",
                            multiline=True,
                        ),
                        bars(
                            502,
                            "Conflicts and continuation",
                            [
                                (
                                    "{{signal}}",
                                    events(PAGES, 'signal=~"has_more|conflict"', "signal"),
                                ),
                                ("Cursor reads", events(PAGES, 'selector="cursor",signal="all"')),
                            ],
                            COUNT
                            + "Across all selectors. Offers and reads are not matched pairs. Conflicts can be the right result.",
                            multiline=True,
                        ),
                        bars(
                            503,
                            "ID lookup outcomes",
                            [
                                (
                                    "{{signal}}",
                                    events(
                                        PAGES,
                                        'selector="ids",signal=~"evidence|unavailable|partial"',
                                        "signal",
                                    ),
                                )
                            ],
                            COUNT
                            + "Flags overlap. Unavailable does not distinguish missing from inaccessible sources.",
                            multiline=True,
                        ),
                    ],
                ),
            ),
            (
                600,
                "Retraction and write recency",
                (
                    7,
                    [
                        bars(
                            601,
                            "Retract receipts",
                            [("{{result}}", events(RESULTS, 'tool="retract"', "result"))],
                            COUNT
                            + "Item positions including repeated retractions. Hidden and missing IDs remain indistinguishable.",
                            multiline=True,
                        ),
                        stat(
                            602,
                            "Time since last write",
                            f"time() - max({metric('knowledge_last_write_timestamp_seconds')} > 0)",
                            "Most recent knowledge write reported at range end. Quiet periods are normal.",
                            "s",
                            1,
                        ),
                    ],
                ),
            ),
            (
                650,
                "Operator extraction and claims",
                (
                    6,
                    [
                        stat(
                            651,
                            "Facts per episode",
                            ratio(
                                events(
                                    "operation_results_total", 'operation="extract",result="facts"'
                                ),
                                events(
                                    "operation_results_total",
                                    'operation="ingest",result="episodes"',
                                ),
                            ),
                            "Observed output divided by ingested episodes. Repeated extraction and inline input can skew the ratio.",
                            "short",
                            2,
                        ),
                        stat(
                            652,
                            "Links per entity",
                            ratio(
                                events(
                                    "operation_results_total", 'operation="extract",result="links"'
                                ),
                                events(
                                    "operation_results_total",
                                    'operation="extract",result="entities"',
                                ),
                            ),
                            "Output ratio for extraction in this range. No observations means no ratio.",
                            "short",
                            2,
                        ),
                        bars(
                            653,
                            "Claim relations by process",
                            [
                                (
                                    "{{instance}}",
                                    ranked(
                                        "sum by (instance) ("
                                        + metric("claim_relations_active")
                                        + ")"
                                    ),
                                )
                            ],
                            "Latest reported samples by process. Incomplete schemas and overlapping namespaces prevent a fleet total.",
                            multiline=True,
                        ),
                    ],
                ),
            ),
            (
                700,
                "Operator pipeline · separate from agent calls",
                (
                    9,
                    [
                        ranking_table(
                            701,
                            "Outputs by type",
                            [
                                (
                                    "{{result}}",
                                    ranked(events("operation_results_total", by="result"), 8),
                                )
                            ],
                            COUNT
                            + "Top eight reported results. Reprocessing can contribute repeatedly.",
                        ),
                        bars(
                            702,
                            "Claim decisions",
                            [
                                (
                                    "{{outcome}}",
                                    ranked(
                                        events(
                                            "claim_pipeline_total", 'stage="reconcile"', "outcome"
                                        )
                                    ),
                                )
                            ],
                            COUNT
                            + "Contradiction and supersession can reflect successful reconciliation.",
                            multiline=True,
                        ),
                        bars(
                            703,
                            "Latest inventory samples",
                            [
                                (
                                    "{{instance}} · {{operation}} · {{result}}",
                                    ranked(
                                        metric(
                                            "operation_stock",
                                            'result=~"active_facts|communities|archival_candidates"',
                                        )
                                    ),
                                )
                            ],
                            "Latest process samples at range end. Samples can represent different namespaces. Do not sum them into a fleet total.",
                            multiline=True,
                        ),
                    ],
                ),
            ),
        ],
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--datasource-uid", help="Pin all queries to this Grafana source")
    parser.add_argument("--output-dir", type=pathlib.Path, default=OUT)
    args = parser.parse_args()
    if args.datasource_uid is not None:
        if not re.fullmatch(r"[a-zA-Z0-9_-]{1,40}", args.datasource_uid):
            parser.error("expected a literal Grafana datasource UID")
        if args.output_dir.resolve() == OUT.resolve():
            parser.error("use a separate --output-dir for site-specific dashboards")
        # Panels, targets and the instance lookup all use this reference.
        DS = {"type": "prometheus", "uid": args.datasource_uid}
    args.output_dir.mkdir(parents=True, exist_ok=True)
    for build in (technical, product):
        document = build()
        if args.datasource_uid:
            variables = document["templating"]["list"]
            variables[:] = [v for v in variables if v["name"] != "datasource"]
        path = args.output_dir / (build.__name__ + ".json")
        path.write_text(json.dumps(document, indent=2, ensure_ascii=False) + "\n")
        print(f"Built {path.name}")
