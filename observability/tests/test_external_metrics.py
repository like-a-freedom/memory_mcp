import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import yaml

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from observability import check_dashboards, check_rules


def metric_contract():
    return check_dashboards.ExternalMetricContract(
        metrics={
            "container_memory_rss": check_dashboards.MetricSpec(
                exporter="cadvisor",
                required_matchers={"service": "memory_mcp"},
                allowed_matchers={"service": frozenset({"memory_mcp"})},
            )
        }
    )


def descendant_panels(row):
    for panel in row.get("panels", []):
        if panel.get("type") == "row":
            yield from descendant_panels(panel)
        else:
            yield panel


class ExternalMetricContractTests(unittest.TestCase):
    def test_sanitized_yaml_contract_is_loaded(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "external_metrics.yml"
            path.write_text(
                "metrics:\n"
                "  - name: container_memory_rss\n"
                "    exporter: cadvisor\n"
                "    required_matchers:\n"
                "      service: memory_mcp\n"
                "    allowed_matchers:\n"
                "      service:\n"
                "        - memory_mcp\n"
            )

            contract = check_dashboards.load_external_metric_contract(path)

        self.assertEqual(contract, metric_contract())

    def test_empty_contract_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "external_metrics.yml"
            path.write_text("metrics: []\n")

            with self.assertRaises(ValueError):
                check_dashboards.load_external_metric_contract(path)

    def test_contract_rejects_identifying_labels(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "external_metrics.yml"
            path.write_text(
                "metrics:\n"
                "  - name: container_memory_rss\n"
                "    exporter: cadvisor\n"
                "    required_matchers:\n"
                "      service: memory_mcp\n"
                "    allowed_matchers:\n"
                "      service: [memory_mcp]\n"
                "      instance: [fixture]\n"
            )

            with self.assertRaises(ValueError):
                check_dashboards.load_external_metric_contract(path)

    def test_unverified_external_family_is_rejected(self):
        errors = check_dashboards.validate_external_expression(
            'container_memory_unverified_bytes{service="memory_mcp"}',
            metric_contract(),
        )

        self.assertEqual(len(errors), 1)

    def test_external_family_name_selector_is_rejected(self):
        errors = check_dashboards.validate_external_expression(
            '{__name__="container_memory_rss",service="memory_mcp"}', None
        )

        self.assertEqual(
            errors,
            ["external metric family selector via `__name__` is unsupported"],
        )

    def test_external_metric_zero_fallback_is_rejected(self):
        errors = check_dashboards.validate_external_expression(
            'container_memory_rss{service="memory_mcp"} or vector(0)',
            metric_contract(),
        )

        self.assertEqual(
            errors,
            ["container_memory_rss: external metric query must not add a zero fallback"],
        )

    def test_unverified_selector_label_is_rejected(self):
        errors = check_dashboards.validate_external_expression(
            'container_memory_rss{service="memory_mcp",role="api"}',
            metric_contract(),
        )

        self.assertEqual(len(errors), 1)

    def test_unverified_selector_value_is_rejected(self):
        errors = check_dashboards.validate_external_expression(
            'container_memory_rss{service="other"}', metric_contract()
        )

        self.assertEqual(len(errors), 1)

    def test_required_matcher_is_enforced(self):
        errors = check_dashboards.validate_external_expression(
            "container_memory_rss{}", metric_contract()
        )

        self.assertEqual(errors, ["container_memory_rss: missing required matcher `service`"])

        broad_contract = check_dashboards.ExternalMetricContract(
            metrics={
                "container_memory_rss": check_dashboards.MetricSpec(
                    exporter="cadvisor",
                    required_matchers={"service": "memory_mcp"},
                    allowed_matchers={"service": frozenset({"memory_mcp", "other"})},
                )
            }
        )
        wrong_value_errors = check_dashboards.validate_external_expression(
            'container_memory_rss{service="other"}', broad_contract
        )

        self.assertEqual(
            wrong_value_errors,
            [('container_memory_rss: required matcher `service` must equal "memory_mcp"')],
        )

    def test_regex_and_negative_matchers_are_rejected(self):
        regex_errors = check_dashboards.validate_external_expression(
            'container_memory_rss{service=~"memory_mcp"}', metric_contract()
        )
        negative_errors = check_dashboards.validate_external_expression(
            'container_memory_rss{service!="memory_mcp"}', metric_contract()
        )
        negative_regex_errors = check_dashboards.validate_external_expression(
            'container_memory_rss{service!~"memory_mcp"}', metric_contract()
        )

        self.assertEqual(
            regex_errors,
            ["container_memory_rss: external selector requires exact equality"],
        )
        self.assertEqual(
            negative_errors,
            ["container_memory_rss: external selector requires exact equality"],
        )
        self.assertEqual(
            negative_regex_errors,
            ["container_memory_rss: external selector requires exact equality"],
        )

    def test_verified_family_and_selector_are_accepted(self):
        errors = check_dashboards.validate_external_expression(
            'container_memory_rss{service="memory_mcp"}', metric_contract()
        )

        self.assertEqual(errors, [])

    def test_external_metric_requires_a_literal_selector(self):
        errors = check_dashboards.validate_external_expression(
            "container_memory_rss", metric_contract()
        )

        self.assertEqual(
            errors,
            ["container_memory_rss: external metric requires a literal selector"],
        )

    def test_selector_with_a_trailing_comma_is_rejected(self):
        errors = check_dashboards.validate_external_expression(
            'container_memory_rss{service="memory_mcp",}', metric_contract()
        )

        self.assertEqual(
            errors, ["container_memory_rss: external metric selector has unsupported syntax"]
        )

    def test_external_query_rejects_identifying_legend_format(self):
        document = {
            "panels": [
                {
                    "targets": [
                        {
                            "expr": 'container_memory_rss{service="memory_mcp"}',
                            "legendFormat": "{{instance}}",
                        }
                    ]
                }
            ]
        }

        self.assertEqual(
            check_dashboards.validate_dashboard_external_metrics(document, metric_contract()),
            ["container_memory_rss: identifying legend label `instance` is forbidden"],
        )

    def test_identifying_selector_labels_are_rejected(self):
        contract = check_dashboards.ExternalMetricContract(
            metrics={
                "container_memory_rss": check_dashboards.MetricSpec(
                    exporter="cadvisor",
                    required_matchers={"service": "memory_mcp"},
                    allowed_matchers={
                        "service": frozenset({"memory_mcp"}),
                        "instance": frozenset({"synthetic-host"}),
                    },
                )
            }
        )
        errors = check_dashboards.validate_external_expression(
            'container_memory_rss{service="memory_mcp",instance="synthetic-host"}',
            contract,
        )

        self.assertEqual(
            errors,
            ["container_memory_rss: identifying selector label `instance` is forbidden"],
        )


def check_dashboards_fixture():
    def panel(pid, y):
        return {
            "type": "stat",
            "title": "Count",
            "id": pid,
            "gridPos": {"x": 0, "y": y, "w": 24, "h": 3},
            "targets": [{"expr": "sum(up)", "instant": True, "range": False}],
        }

    return {
        "panels": [
            {
                "type": "row",
                "title": "Overview",
                "id": 1,
                "collapsed": False,
                "gridPos": {"x": 0, "y": 0, "w": 24, "h": 1},
                "panels": [],
            },
            panel(2, 1),
            {
                "type": "row",
                "title": "Details",
                "id": 3,
                "collapsed": True,
                "gridPos": {"x": 0, "y": 4, "w": 24, "h": 1},
                "panels": [panel(4, 5)],
            },
        ]
    }


class DashboardMetricContractTests(unittest.TestCase):
    def panels(self, name):
        path = Path(__file__).resolve().parents[1] / "dashboards" / f"{name}.json"
        return list(descendant_panels(json.loads(path.read_text())))

    def test_resource_diagnostics_use_application_metrics_without_zero_fill(self):
        queries = [t["expr"] for panel in self.panels("technical") for t in panel["targets"]]
        expressions = "\n".join(queries)
        required = {
            "preflight_body_bytes",
            "preflight_refusals_total",
            "preflight_reserved_requests",
            "preflight_reserved_bytes",
            "tenant_runtime_count",
            "context_cache_accounted_bytes",
            "query_cache_accounted_bytes",
            "background_embedding_admitted_tasks",
            "background_embedding_running_tasks",
            "background_embedding_retained_bytes",
        }
        missing = {name for name in required if f"memory_http_{name}{{" not in expressions}
        self.assertEqual(missing, set())
        self.assertNotIn("or vector(0)", expressions)

    def test_allocator_ratio_compares_matching_arena_totals(self):
        queries = [
            t["expr"]
            for panel in self.panels("technical")
            for t in panel["targets"]
            if "memory_alloc_" in t["expr"]
        ]
        expressions = "\n".join(queries)
        required = {"arena", "in_use", "free", "mmap", "heap", "keepcost"}
        missing = {name for name in required if f"memory_alloc_{name}_bytes{{" not in expressions}
        self.assertEqual(missing, set())
        (ratio,) = (q for q in queries if " / " in q)
        self.assertIn("sum(memory_alloc_in_use_bytes{", ratio)
        self.assertIn("sum(memory_alloc_arena_bytes{", ratio)
        self.assertIn("> 0", ratio)
        self.assertNotIn("heap", ratio)

    def test_panels_keep_the_selected_instance_scope(self):
        queries = [
            t["expr"]
            for name in ("technical", "product")
            for panel in self.panels(name)
            for t in panel["targets"]
        ]
        selectors = [
            selector
            for q in queries
            for selector in re.findall(
                r"(?:memory_[a-z0-9_]+|\bup)\{([^}]*)}", q.replace("${instance:regex}", "a|b")
            )
        ]
        self.assertTrue(selectors)
        self.assertEqual(
            [s for s in selectors if 'job="memory_mcp"' not in s or 'instance=~"a|b"' not in s], []
        )

    def test_recall_flags_are_checked_even_after_the_grafana_instance_selector(self):
        expr = 'memory_agent_recall_pages_total{instance=~"${instance:regex}",signal!~"all|search_hints|typo"}'
        self.assertEqual(
            check_rules.unknown_label_values(expr, check_rules.bounded_vocabulary()),
            ['signal="typo"'],
        )

    def test_receipt_status_does_not_validate_an_operator_result(self):
        expr = (
            'memory_agent_results_total{result="warning"} + '
            'memory_operation_results_total{result=~"facts|warning"}'
        )
        self.assertEqual(
            check_rules.unknown_label_values(expr, check_rules.bounded_vocabulary()),
            ['result="warning"'],
        )

    def test_cross_dashboard_links_keep_time_and_filters(self):
        path = Path(__file__).resolve().parents[1] / "dashboards"
        source = json.loads((path / "product.json").read_text())
        target = json.loads((path / "technical.json").read_text())
        for doc, peer in [(source, target), (target, source)]:
            (link,) = doc["links"]
            self.assertTrue(link["keepTime"] and link["includeVars"])
            self.assertTrue(link["url"].startswith(f"/d/{peer['uid']}/"))

    @unittest.skipUnless(os.environ.get("PROMTOOL"), "requires promtool")
    def test_panel_results_under_sparse_traffic_resets_and_scrape_failures(self):
        # Evaluate the committed dashboard expressions, including instance
        # interpolation. A separate copy of the PromQL could silently drift.
        def query(name, pid):
            (panel,) = (p for p in self.panels(name) if p["id"] == pid)
            (target,) = panel["targets"]
            return target["expr"].replace("${instance:regex}", "a|b").replace("$__range", "1h")

        def sample(metric, values, instance="a", job="memory_mcp", **labels):
            labels.update(job=job, instance=instance)
            matchers = ",".join(f'{key}="{value}"' for key, value in labels.items())
            return {"series": f"{metric}{{{matchers}}}", "values": values}

        def expect(expr, value, at="1h"):
            samples = [] if value is None else [{"labels": "{}", "value": value}]
            return {"expr": expr, "eval_time": at, "exp_samples": samples}

        pages = "memory_agent_recall_pages_total"
        requests = "memory_http_requests_total"
        health = query("technical", 101)
        share = query("product", 104)
        tests = [
            {
                "name": "Search excludes IDs, unrelated jobs and unselected replicas",
                "input_series": [
                    sample(pages, "0+4x60", selector="query", signal="all"),
                    sample(pages, "0+1x60", selector="query", signal="evidence"),
                    sample(pages, "0+6x60", selector="ids", signal="all"),
                    sample(pages, "0+8x60", instance="c", selector="query", signal="all"),
                    sample(pages, "0+9x60", job="other", selector="query", signal="all"),
                ],
                "promql_expr_test": [expect(query("product", 103), 240), expect(share, 0.25)],
            },
            {
                "name": "Idle search has no percentage and unmeasured traffic has no error count",
                "input_series": [sample(pages, "5x60", selector="query", signal="all")],
                "promql_expr_test": [expect(share, None), expect(query("technical", 103), None)],
            },
            {
                "name": "Traffic includes negotiation but the availability denominator excludes refusals",
                "input_series": [
                    sample(requests, "0+3x60", route="/prefix/mcp", outcome="2xx"),
                    sample(requests, "0+6x60", route="/mcp", outcome="4xx"),
                    sample(requests, "0+1x60", route="/mcp", outcome="5xx"),
                    sample(requests, "0+7x60", route="/other", outcome="5xx"),
                ],
                "promql_expr_test": [
                    expect(query("technical", 102), 600),
                    expect(query("technical", 103), 60),
                    expect(query("technical", 302), 0.25),
                ],
            },
            {
                "name": "Reset on a single process cannot reset the fleet",
                "input_series": [
                    sample("memory_agent_commits_total", "0+1x30 1+1x29"),
                    sample("memory_agent_commits_total", "0+2x60", instance="b"),
                ],
                "promql_expr_test": [expect(query("product", 102), 180)],
            },
            {
                "name": "Worst target wins through down, missing marker and recovery",
                "input_series": [
                    sample("up", "1x60"),
                    sample("memory_build_info", "1x60"),
                    sample("up", "0x10 1x49", instance="b"),
                    sample("memory_build_info", "_x20 1x39", instance="b"),
                ],
                "promql_expr_test": [
                    expect(health, 0, "5m"),
                    expect(health, 1, "15m"),
                    expect(health, 2, "30m"),
                ],
            },
        ]
        with tempfile.TemporaryDirectory() as directory:
            fixture = Path(directory) / "panels.yml"
            fixture.write_text(yaml.safe_dump({"evaluation_interval": "1m", "tests": tests}))
            subprocess.run(
                [os.environ["PROMTOOL"], "test", "rules", fixture.name],
                cwd=directory,
                check=True,
                timeout=7,
            )

    def test_disallows_duplicate_panel_ids_in_different_rows(self):
        document = check_dashboards_fixture()
        document["panels"][-1]["panels"][0]["id"] = 2
        failures = []
        check_dashboards.check_layout(Path("test.json"), document, failures)
        self.assertEqual(len(failures), 1)
        self.assertIn("duplicate ID", failures[0])

    def test_disallows_a_stale_range_value_in_a_stat(self):
        document = check_dashboards_fixture()
        document["panels"][1]["targets"][0].update(instant=False, range=True)
        failures = []
        check_dashboards.check_layout(Path("test.json"), document, failures)
        self.assertEqual(len(failures), 1)
        self.assertIn("instant query", failures[0])

    def test_disallows_nested_children_in_expanded_row(self):
        document = check_dashboards_fixture()
        document["panels"][0]["panels"] = [document["panels"].pop(1)]
        failures = []
        check_dashboards.check_layout(Path("test.json"), document, failures)
        self.assertIn("expanded row", failures[0])

    def test_allocator_in_use_fraction_uses_matching_mallinfo_scope(self):
        rules_path = Path(__file__).resolve().parents[1] / "recording_rules.yml"
        rules = yaml.safe_load(rules_path.read_text())
        allocator_group = next(
            group for group in rules["groups"] if group["name"] == "memory-allocator"
        )
        ratio_rule = next(
            rule
            for rule in allocator_group["rules"]
            if rule["record"] == "memory:alloc:arena_in_use_ratio"
        )

        self.assertEqual(
            " ".join(ratio_rule["expr"].split()),
            "memory_alloc_in_use_bytes / (memory_alloc_arena_bytes > 0)",
        )

    def test_app_body_distribution_uses_exported_metric_type(self):
        (query,) = (
            target["expr"]
            for panel in self.panels("technical")
            for target in panel["targets"]
            if "memory_http_preflight_body_bytes" in target["expr"]
        )
        self.assertIn('quantile="0.95"', query)
        self.assertNotIn("_bucket", query)
        self.assertNotIn("{le=", query)

    def test_external_series_without_a_verified_contract_are_rejected(self):
        document = {
            "panels": [{"targets": [{"expr": 'node_memory_MemAvailable_bytes{job="node"}'}]}]
        }

        errors = check_dashboards.validate_dashboard_external_metrics(document, None)

        self.assertEqual(
            errors,
            ["unverified external metric family `node_memory_MemAvailable_bytes`"],
        )

    def test_dashboard_document_walks_nested_rows(self):
        document = {
            "panels": [
                {
                    "type": "row",
                    "title": "outer",
                    "panels": [
                        {
                            "type": "row",
                            "title": "inner",
                            "panels": [
                                {
                                    "type": "timeseries",
                                    "title": "memory",
                                    "targets": [{"expr": 'container_memory_rss{service="other"}'}],
                                }
                            ],
                        }
                    ],
                }
            ]
        }

        errors = check_dashboards.validate_dashboard_external_metrics(document, metric_contract())

        self.assertEqual(
            errors,
            ["container_memory_rss: unverified selector value for `service`"],
        )


if __name__ == "__main__":
    unittest.main(testRunner=unittest.TextTestRunner(stream=sys.stdout))
