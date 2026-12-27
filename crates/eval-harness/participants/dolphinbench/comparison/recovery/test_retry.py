"""Budget and replacement behavior of the separate Terra supplement."""

import unittest


class Recovery(unittest.TestCase):
    def test_only_interrupted_http429_judges_may_receive_a_new_reservation(self):
        from comparison.recovery.retry import eligible

        def row(index, role="judge", status="interrupted", failure="http429"):
            return {
                "case": index,
                "arm": "overlap",
                "role": role,
                "status": status,
                "failure": failure,
            }

        costs = [
            row(3),
            row(7, "actor"),
            row(8, status="recorded"),
            row(9, failure="timeout"),
            row(11, failure="overloaded"),
        ]
        self.assertEqual(eligible(costs), ["03-overlap-judge"])

    def test_second_round_is_only_for_another_http429_and_there_is_no_third(self):
        from comparison.recovery.retry import pending

        limited = {"status": "interrupted", "failure": "http429"}
        success = {"status": "recorded"}
        signals = {
            "01-ranked-judge": [limited, limited],
            "02-ranked-judge": [success],
            "03-ranked-judge": [limited],
            "04-overlap-judge": [{"status": "interrupted", "failure": "timeout"}],
        }
        self.assertEqual(pending(signals), ["2-03-ranked-judge"])

    def test_limit_rejects_a_panel_that_could_exceed_forty_attempts(self):
        from comparison.recovery.retry import pending

        with self.assertRaisesRegex(ValueError, "budget"):
            pending({f"{i:02}-ranked-judge": [] for i in range(21)})

    def test_existing_success_cannot_be_overwritten_even_by_a_later_record(self):
        from comparison.recovery.retry import supplemental

        row = {
            "case": 4,
            "arm": "overlap",
            "direct": True,
            "combined": False,
            "supported": "no",
        }
        with self.assertRaisesRegex(ValueError, "original"):
            supplemental([row], {"04-overlap-judge": "yes"})

    def test_judge_approval_does_not_turn_a_wrong_effect_into_a_success(self):
        from comparison.recovery.retry import supplemental

        rows = [
            {
                "case": 4,
                "arm": "overlap",
                "direct": False,
                "combined": None,
                "supported": None,
            },
            {
                "case": 4,
                "arm": "ranked",
                "direct": True,
                "combined": True,
                "supported": "yes",
            },
        ]
        (pair,) = supplemental(rows, {"04-overlap-judge": "yes"})
        self.assertEqual(pair["combined"], "ranked_only")
        self.assertIsNone(rows[0]["combined"])

    def test_export_refuses_an_unregistered_retry(self):
        from pathlib import Path
        from tempfile import TemporaryDirectory

        from comparison.recovery.retry import audit

        with TemporaryDirectory() as root:
            folder = Path(root)
            (folder / "attempts").mkdir()
            (folder / "reservations").write_text("1-04-ranked-judge\n")
            (folder / "attempts" / "1-04-ranked-judge").mkdir()
            with self.assertRaisesRegex(ValueError, "reservation"):
                audit(folder, {"04-overlap-judge": "input"})

    def test_supplement_never_asks_luna_or_opens_a_successful_slot(self):
        from pathlib import Path
        from tempfile import TemporaryDirectory

        from comparison.recovery.retry import bind

        with TemporaryDirectory() as root:
            out = Path(root)
            (out / "attempts").mkdir()
            row = {
                "case": 3,
                "arm": "overlap",
                "role": "actor",
                "status": "interrupted",
                "failure": "http429",
            }
            self.assertEqual(bind(out, [row]), {})


class Dispatch(unittest.IsolatedAsyncioTestCase):
    async def test_only_terra_runs_in_original_order_with_one_extra_round(self):
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from unittest.mock import AsyncMock, MagicMock, patch

        from comparison.recovery.retry import execute

        out = Path(self.enterContext(TemporaryDirectory()))
        auth = out / "offline"
        auth.touch()
        client = AsyncMock()
        client.start.side_effect = [
            ValueError(
                "Codex request failed (responseStreamDisconnected, HTTP=429, willRetry=False)"
            ),
            TimeoutError(),
            ValueError(
                "Codex request failed (httpConnectionFailed, HTTP=429, willRetry=False)"
            ),
        ]
        connection = MagicMock()
        connection.__aenter__.return_value = client
        with (
            patch("native_transport.isolated", return_value=connection),
            patch("asyncio.sleep", new=AsyncMock()),
        ):
            await execute(
                out,
                {"05-overlap-judge": "alpha", "05-ranked-judge": "beta"},
                None,
                auth,
                lambda: None,
            )
        self.assertEqual(
            [
                (call.args[0]["model"], call.args[1])
                for call in client.start.await_args_list
            ],
            [
                ("gpt-6.1-terra", "alpha"),
                ("gpt-6.1-terra", "beta"),
                ("gpt-6.1-terra", "alpha"),
            ],
        )
        self.assertEqual(
            (out / "reservations").read_text().splitlines(),
            ["1-05-overlap-judge", "1-05-ranked-judge", "2-05-overlap-judge"],
        )

    def test_unregistered_primary_cannot_authorize_spending(self):
        from pathlib import Path
        from tempfile import TemporaryDirectory

        from comparison.recovery.retry import original

        with TemporaryDirectory() as root:
            out = Path(root)
            (out / "plan.json").write_text('{"ceiling":96}')
            with self.assertRaisesRegex(ValueError, "registered"):
                original(out, None)
