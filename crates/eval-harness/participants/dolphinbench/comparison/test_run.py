"""Accounting at the public report boundary."""

import unittest
from pathlib import Path
from tempfile import TemporaryDirectory


class Report(unittest.TestCase):
    def test_reserved_interruption_is_distinct_from_an_untouched_slot(self):
        from comparison.run import reading

        with TemporaryDirectory() as root:
            folder = Path(root) / "actor"
            before = reading(folder, "actor", "packet")
            folder.mkdir()
            after = reading(folder, "actor", "packet")
        self.assertEqual(before, (None, {"status": "unstarted", "reserved": 0}))
        self.assertEqual(after, (None, {"status": "interrupted", "reserved": 1}))

    def test_both_searches_get_the_same_24_topics_and_half_the_first_positions(self):
        from comparison.run import schedule

        order = schedule()
        self.assertEqual(len(order), 48)
        self.assertEqual(
            set(order), {(i, arm) for i in range(24) for arm in ("ranked", "overlap")}
        )
        self.assertEqual(sum(a == "ranked" for _, a in order[::2]), 12)
        self.assertEqual([i for i, _ in order[::2]], [i for i, _ in order[1::2]])

    def test_paired_report_separates_search_work_and_model_costs_even_without_grades(
        self,
    ):
        from comparison.evidence import Page
        from comparison.run import report

        with TemporaryDirectory() as root:
            attempts = Path(root) / "attempts"
            attempts.mkdir()
            (attempts / "00-overlap-actor").mkdir()
            (Path(root) / "reservations").write_text("00-overlap-actor\n")
            view = Page("{}", "DF", 178, 1, 567, 1320)
            rows, costs, pairs = report(
                attempts,
                [{"ranked": view, "overlap": view}],
                [{"kind": "join", "label": "A", "support": "DF"}],
            )
        self.assertEqual(pairs[0]["direct"], "unresolved")
        self.assertEqual(pairs[0]["combined"], "unresolved")
        self.assertEqual(rows[1]["search_us"], 1320)
        self.assertEqual(rows[0]["record_bytes"], 178)
        self.assertEqual(sum(r["reserved"] for r in costs), 1)
        self.assertEqual(len(costs), 4)

    def test_unregistered_attempt_cannot_be_ignored(self):
        from comparison.run import report

        with TemporaryDirectory() as root:
            (Path(root) / "extra").mkdir()
            with self.assertRaisesRegex(ValueError, "reservation"):
                report(Path(root), [], [])

    def test_scoring_cannot_swap_keys_across_histories(self):
        from comparison.run import validate_keys

        key = {"topic": "boat", "support": "A", "label": "Dock", "kind": "single"}
        with self.assertRaisesRegex(ValueError, "key"):
            validate_keys([{"topic": "tram", "messages": ["Dock"]}], [key])


class Launch(unittest.IsolatedAsyncioTestCase):
    async def test_timeout_keeps_a_timed_reservation_without_a_judgment(self):
        from comparison.run import reading, record

        async def offline_timeout(cli, auth, path, text, options):
            path.mkdir()
            raise TimeoutError()

        with TemporaryDirectory() as root:
            folder = Path(root) / "attempts" / "00-ranked-actor"
            folder.parent.mkdir()
            reply = await record(
                folder, "actor", "packet", None, None, invoke=offline_timeout
            )
            _, cost = reading(folder, "actor", "packet")
        self.assertIsNone(reply)
        self.assertEqual(cost["failure"], "timeout")
        self.assertGreaterEqual(cost["elapsed_ms"], 0)
        self.assertEqual(cost["reserved"], 1)

    async def test_lost_attempt_cannot_be_reported_as_unstarted(self):
        from comparison.run import report

        with TemporaryDirectory() as root:
            output = Path(root)
            (output / "attempts").mkdir()
            (output / "reservations").write_text("00-ranked-actor\n")
            with self.assertRaisesRegex(ValueError, "reservation"):
                report(output / "attempts", [], [])

    async def test_changed_plan_stops_before_a_paid_attempt(self):
        from comparison.run import check_plan

        with TemporaryDirectory() as root:
            plan = Path(root) / "plan.json"
            plan.write_text('{"ceiling":97}')
            with self.assertRaisesRegex(ValueError, "changed"):
                check_plan(plan, {"ceiling": 96}, {"ceiling": 96})

    async def test_duplicate_launch_rejected_even_with_only_the_ledger(self):
        from comparison.run import execute

        with TemporaryDirectory() as root:
            output = Path(root)
            (output / "reservations").touch()
            with self.assertRaisesRegex(ValueError, "reservations"):
                await execute(output, None, None, [], lambda: None)

    async def test_cli_change_alone_stops_dispatch(self):
        from comparison.run import check_plan

        with TemporaryDirectory() as root:
            plan = Path(root) / "plan.json"
            plan.write_text('{"cli":"frozen"}')
            with self.assertRaisesRegex(ValueError, "changed"):
                check_plan(plan, {"cli": "frozen"}, {"cli": "new"})

    async def test_interrupted_actor_ends_arm_without_reserving_judge(self):
        from comparison.run import run_arm

        async def unavailable(cli, auth, path, text, options):
            path.mkdir()
            raise ValueError(
                "Codex request failed (serverOverloaded, HTTP=None, willRetry=False)"
            )

        async def ready():
            pass

        with TemporaryDirectory() as root:
            output = Path(root)
            attempts = output / "attempts"
            attempts.mkdir()
            await run_arm(
                attempts, "00-ranked", "packet", None, None, ready, invoke=unavailable
            )
            self.assertEqual(
                (output / "reservations").read_text().splitlines(), ["00-ranked-actor"]
            )
            self.assertFalse((attempts / "00-ranked-judge").exists())

    async def test_http429_before_streaming_is_also_a_timed_interruption(self):
        from comparison.run import reading, record

        async def limited(cli, auth, path, text, options):
            path.mkdir()
            raise ValueError(
                "Codex request failed (httpConnectionFailed, HTTP=429, willRetry=False)"
            )

        with TemporaryDirectory() as root:
            folder = Path(root) / "attempts" / "00-ranked-actor"
            folder.parent.mkdir()
            await record(folder, "actor", "packet", None, None, invoke=limited)
            _, cost = reading(folder, "actor", "packet")
        self.assertEqual(cost["failure"], "http429")
        self.assertGreaterEqual(cost["elapsed_ms"], 0)

    def test_dirty_harness_invalidates_the_dispatch_manifest(self):
        from types import SimpleNamespace
        from unittest.mock import patch

        from comparison.run import manifest
        from release import PIN

        with TemporaryDirectory() as root:
            output = Path(root)
            cli = output / "codex"
            cli.touch()
            (output / "evidence.json").touch()
            pages = dict.fromkeys(["ranked", "overlap"], SimpleNamespace(text="{}"))
            with (
                patch(
                    "subprocess.check_output",
                    side_effect=[PIN["commit"], " M harness/runner.py"],
                ),
                self.assertRaisesRegex(ValueError, "harness"),
            ):
                manifest(output, cli, [pages] * 24)

    async def test_drift_after_decision_stops_before_reserving_the_judge(self):
        from types import SimpleNamespace
        from unittest.mock import AsyncMock, MagicMock, patch

        from comparison.run import execute
        from test_native import usage

        output = Path(self.enterContext(TemporaryDirectory()))
        auth = output / "offline"
        auth.touch()
        client = AsyncMock()
        client.start.return_value = ("thread", "turn")
        client.read.side_effect = [
            {
                "method": "item/completed",
                "params": {
                    "item": {
                        "type": "userMessage",
                        "content": [{"type": "text", "text": "{}"}],
                    }
                },
            },
            {
                "method": "item/completed",
                "params": {
                    "item": {
                        "type": "agentMessage",
                        "phase": "final_answer",
                        "text": '{"decision":"abstain","label":"","reason":"Missing."}',
                    }
                },
            },
            {"method": "thread/tokenUsage/updated", "params": {"tokenUsage": usage(1)}},
            {
                "method": "turn/completed",
                "params": {"turn": {"id": "turn", "status": "completed"}},
            },
        ]
        connection = MagicMock()
        connection.__aenter__.return_value = client
        pages = dict.fromkeys(["ranked", "overlap"], SimpleNamespace(text="{}"))

        def verify():
            if (output / "reservations").stat().st_size:
                raise ValueError("experiment changed")

        with (
            patch("native_transport.isolated", return_value=connection),
            patch("asyncio.sleep", new=AsyncMock()),
            self.assertRaisesRegex(ValueError, "experiment changed"),
        ):
            await execute(output, None, auth, [pages] * 24, verify)
        (slot,) = (output / "reservations").read_text().splitlines()
        self.assertTrue(slot.endswith("-actor"))
        self.assertEqual(client.start.await_count, 1)
