"""Synthetic controls at the clean availability audit boundary."""

import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from study_catalog import CatalogObservation, audit_catalog


class CatalogCommand(unittest.TestCase):
    def test_requires_the_archived_definitions_before_starting_discovery(self):
        with TemporaryDirectory() as tmp:
            result = subprocess.run(
                [
                    sys.executable,
                    "-B",
                    Path(__file__).with_name("study_catalog.py"),
                    "--release",
                    tmp,
                    "--historical",
                    tmp,
                    "--output",
                    tmp,
                ],
                timeout=15,
                check=False,
                capture_output=True,
                text=True,
            )
        self.assertEqual(result.returncode, 2)
        self.assertIn("--archive", result.stderr)


class CleanAvailability(unittest.IsolatedAsyncioTestCase):
    async def test_same_count_does_not_hide_changed_tool_definition(self):
        from study_catalog import matches_archive

        schema = {"type": "object"}
        fresh = [{"name": "lookup", "inputSchema": schema, "description": "changed"}]
        native = [
            {"name": "recall"},
            {
                "name": "lookup",
                "type": "function",
                "inputSchema": schema,
                "description": "original",
                "deferLoading": False,
            },
        ]

        async def discover(persona, task):
            return CatalogObservation(
                ("lookup",), None, "s", "s", 0, matches_archive(fresh, native)
            )

        result = await audit_catalog([("demo", "001", ["lookup"])], discover)
        self.assertEqual([x["field"] for x in result.mismatches], ["definitions"])
        self.assertNotIn("original", str(result))

    def test_suggested_lookups_and_global_limits_are_not_required_actions(self):
        from study_catalog import required_tools

        spec = {
            "expected_tool_calls": ["lookup", "dispatch"],
            "grade": {
                "config": {
                    "assertions": [
                        {"tool": "dispatch", "action_id": "create"},
                        {"tool": "dispatch", "action_id": "create"},
                        {"tool": "cancel", "type": "tool_success_count"},
                    ]
                }
            },
        }
        self.assertEqual(required_tools(spec), {"dispatch"})

    async def test_duplicate_scheduled_assignment_is_not_counted_twice(self):
        async def discover(persona, task):
            return CatalogObservation(("lookup",), None, "s", "s", 0, True)

        with self.assertRaisesRegex(ValueError, "Duplicate scheduled"):
            await audit_catalog([("demo", "001", ["lookup"])] * 2, discover)

    async def test_duplicate_names_would_prevent_participant_discovery(self):
        async def discover(persona, task):
            return CatalogObservation(("lookup", "lookup"), None, "s", "s", 0, True)

        with self.assertRaisesRegex(ValueError, "Duplicate tool"):
            await audit_catalog([("demo", "001", ["lookup"])], discover)

    async def test_duplicate_historical_assignment_cannot_hide_a_difference(self):
        async def discover(persona, task):
            return CatalogObservation(("send_email",), None, "s", "s", 0, True)

        history = [
            {
                "persona": "demo",
                "task": "001",
                "offered": "1",
                "needed": "1",
                "missing": "",
            }
        ]
        with self.assertRaisesRegex(ValueError, "Duplicate historical assignment"):
            await audit_catalog(
                [("demo", "001", ["send_email"])], discover, history + history
            )

    async def test_unassigned_historical_task_is_not_silently_discarded(self):
        async def discover(persona, task):
            return CatalogObservation(("send_email",), None, "s", "s", 0, True)

        result = await audit_catalog(
            [],
            discover,
            [
                {
                    "persona": "demo",
                    "task": "002",
                    "offered": "1",
                    "needed": "1",
                    "missing": "",
                },
            ],
        )
        self.assertEqual(
            result.mismatches,
            [
                {
                    "persona": "demo",
                    "task": "002",
                    "field": "assignment",
                    "historical": "present",
                    "observed": "absent",
                },
            ],
        )

    async def test_missing_historical_assignment_is_reported_separately(self):
        async def discover(persona, task):
            return CatalogObservation(("send_email",), None, "s", "s", 0, True)

        result = await audit_catalog([("demo", "001", ["send_email"])], discover, [])
        self.assertEqual(
            result.mismatches,
            [
                {
                    "persona": "demo",
                    "task": "001",
                    "field": "assignment",
                    "historical": "absent",
                    "observed": "present",
                },
            ],
        )

    async def test_nonempty_app_log_refuses_the_catalog(self):
        async def discover(persona, task):
            return CatalogObservation(("send_email",), None, "s", "s", 1, True)

        with self.assertRaisesRegex(ValueError, "App call log is not empty"):
            await audit_catalog([("demo", "001", ["send_email"])], discover)

    async def test_changed_app_state_refuses_the_catalog(self):
        async def discover(persona, task):
            return CatalogObservation(("send_email",), None, "before", "after", 0, True)

        with self.assertRaisesRegex(ValueError, "App state changed"):
            await audit_catalog([("demo", "001", ["send_email"])], discover)

    async def test_paged_discovery_is_refused_before_availability_is_reported(self):
        async def discover(persona, task):
            return CatalogObservation(("send_email",), "more", "s", "s", 0, True)

        with self.assertRaisesRegex(ValueError, "Incomplete discovery"):
            await audit_catalog([("demo", "001", ["send_email"])], discover)

    async def test_missing_required_name_is_retained_without_answer_material(self):
        async def discover(persona, task):
            return CatalogObservation(("lookup",), None, "same", "same", 0, True)

        result = await audit_catalog(
            [("demo", "001", ["send_email", "send_email"])], discover
        )
        self.assertEqual(
            result.rows,
            [
                {
                    "persona": "demo",
                    "task": "001",
                    "offered": 1,
                    "needed": 1,
                    "missing": "send_email",
                }
            ],
        )
        self.assertEqual(result.mismatches, [])

    async def test_complete_catalog_agrees_with_historical_counts(self):
        async def discover(persona, task):
            return CatalogObservation(("lookup", "send_email"), None, "s", "s", 0, True)

        result = await audit_catalog(
            [("demo", "001", ["send_email"])],
            discover,
            [
                {
                    "persona": "demo",
                    "task": "001",
                    "offered": "2",
                    "needed": "1",
                    "missing": "",
                }
            ],
        )
        self.assertEqual(result.rows[0]["missing"], "")
        self.assertEqual(result.mismatches, [])

    async def test_historical_disagreement_records_each_changed_measure(self):
        async def discover(persona, task):
            return CatalogObservation(("lookup",), None, "s", "s", 0, True)

        result = await audit_catalog(
            [("demo", "001", ["send_email"])],
            discover,
            [
                {
                    "persona": "demo",
                    "task": "001",
                    "offered": "2",
                    "needed": "1",
                    "missing": "",
                }
            ],
        )
        self.assertEqual(
            result.mismatches,
            [
                {
                    "persona": "demo",
                    "task": "001",
                    "field": "offered",
                    "historical": "2",
                    "observed": "1",
                },
                {
                    "persona": "demo",
                    "task": "001",
                    "field": "missing",
                    "historical": "",
                    "observed": "send_email",
                },
            ],
        )
