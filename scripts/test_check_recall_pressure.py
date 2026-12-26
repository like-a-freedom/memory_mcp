"""Exercise pressure measurements with two controlled readers of one catalog."""

import contextlib
import io
import tempfile
import unittest
from pathlib import Path
from unittest.mock import AsyncMock, MagicMock, patch

import check_recall_pressure as pressure


class LargeCatalog(unittest.TestCase):
    def test_bad_insert_stops_the_run_without_printing_values(self):
        response = MagicMock(status=200)
        response.read.return_value = (
            b'[{"status":"OK"},{"status":"ERR","result":"private value"},'
            b'{"status":"OK"},{"status":"OK"}]'
        )
        with (
            patch.object(pressure, "endpoint", return_value="127.0.0.1:1234"),
            patch("http.client.HTTPConnection") as connect,
        ):
            connect.return_value.getresponse.return_value = response
            with self.assertRaisesRegex(RuntimeError, "^Catalog seed failed$"):
                pressure.seed_catalog(
                    pressure.LocalDatabase(Path("home"), "local", "secret")
                )
        connect.return_value.close.assert_called_once()


class DenseHistory(unittest.IsolatedAsyncioTestCase):
    async def test_each_summary_uses_one_of_the_same_independent_roots(self):
        stored = [{"id": f"src-{i}", "status": "stored"} for i in range(96)]
        call = AsyncMock(
            side_effect=[
                {"results": stored[start : start + 32]} for start in range(0, 96, 32)
            ]
        )

        @contextlib.asynccontextmanager
        async def open_writer(*args):
            yield call

        with (
            patch.object(pressure, "client", open_writer),
            patch.object(pressure, "endpoint", return_value="local"),
            contextlib.redirect_stdout(io.StringIO()),
        ):
            await pressure.seed(
                "trial",
                pressure.LocalDatabase(Path("home"), "db", ""),
                count=96,
                inspections=True,
                with_dependencies="dense",
            )

        roots, second, third = [x.args[1]["items"] for x in call.await_args_list]
        self.assertFalse(any("based_on" in item for item in roots))
        expected = [[f"src-{i}"] for i in range(32)]
        self.assertEqual([x.get("based_on") for x in second], expected)
        self.assertEqual([x.get("based_on") for x in third], expected)


class WithdrawBasis(unittest.IsolatedAsyncioTestCase):
    async def seed_linked(self, child, mode="sparse", count=64):
        stored = [{"id": f"src-{i}", "status": "stored"} for i in range(count)]
        call = AsyncMock(
            side_effect=[
                *({"results": stored[i : i + 32]} for i in range(0, count, 32)),
                {"items": [{"id": child, "attribution": {"based_on": ["src-0"]}}]},
                {"results": [{"id": "src-0", "status": "retracted"}]},
            ]
        )

        @contextlib.asynccontextmanager
        async def open_writer(*args):
            yield call

        with (
            patch.object(pressure, "client", open_writer),
            patch.object(pressure, "endpoint", return_value="local"),
            contextlib.redirect_stdout(io.StringIO()),
        ):
            hidden = await pressure.seed(
                "trial",
                pressure.LocalDatabase(Path("home"), "db", ""),
                count=count,
                inspections=True,
                with_dependencies=mode,
                withdraw_basis=True,
            )
        return call, hidden

    async def test_withdraws_only_the_common_basis_of_the_returned_summaries(self):
        call, hidden = await self.seed_linked("src-37")
        self.assertEqual(call.await_args.args[0], "retract")
        self.assertEqual(call.await_args.args[1]["ids"], ["src-0"])
        self.assertEqual(hidden, {"src-0", *(f"src-{i}" for i in range(33, 64, 4))})

    async def test_rejects_an_unrelated_summary(self):
        with self.assertRaisesRegex(AssertionError, "seeded"):
            await self.seed_linked("alien")

    async def test_dense_withdrawal_spares_older_reassessments(self):
        call, hidden = await self.seed_linked("src-255", "dense", 256)
        older = call.await_args_list[1].args[1]["items"]
        newest = call.await_args_list[-3].args[1]["items"]
        self.assertTrue(all(item["based_on"][0] not in hidden for item in older))
        self.assertEqual([item["based_on"] for item in newest], [["src-0"]] * 32)
        self.assertEqual(hidden, {"src-0", *(f"src-{i}" for i in range(64, 256))})

    async def test_direct_evidence_without_a_basis_is_still_valid(self):
        row = {"id": "neighbor", "content": "Station inspection", "attribution": {}}
        call = AsyncMock(return_value={"items": [row]})
        await pressure.timed_recall(
            call, "all", {"query": "station"}, True, hidden={"src-4", "src-37"}
        )

    async def test_an_active_item_cannot_mask_a_preview_with_a_withdrawn_basis(self):
        primary = {"id": "neighbor", "content": "Station inspection", "attribution": {}}
        preview = {"id": "other", "attribution": {"based_on": ["src-4"]}}
        call = AsyncMock(return_value={"items": [primary], "other_matches": [preview]})
        with self.assertRaisesRegex(AssertionError, "withdrawn"):
            await pressure.timed_recall(
                call, "all", {"query": "station"}, True, hidden={"src-4"}
            )

    async def test_a_withdrawn_basis_cannot_supply_a_new_page(self):
        row = {
            "id": "src-37",
            "content": "Reassessment. Station inspection",
            "attribution": {"based_on": ["src-4"]},
        }
        call = AsyncMock(return_value={"items": [row]})
        with self.assertRaisesRegex(AssertionError, "withdrawn"):
            await pressure.timed_recall(
                call,
                "derived",
                {"query": "reassessment"},
                True,
                hidden={"src-4", "src-37"},
            )


class CompareRecall(unittest.IsolatedAsyncioTestCase):
    async def compare(self, reference):
        calls = []

        @contextlib.asynccontextmanager
        async def open_reader(binary, home, address, password):
            async def call(tool, args):
                calls.append((binary, address, tool, args))
                if binary == "reference" and isinstance(reference, Exception):
                    raise reference
                return {
                    "items": [{"id": "source", "content": "Station inspection"}],
                    "cursor": binary + "-cursor",
                    "snapshot": binary + "-snapshot",
                    "known_at": binary + "-time",
                    **(reference if binary == "reference" else {}),
                }

            yield call

        with (
            tempfile.TemporaryDirectory() as home,
            patch.object(pressure, "client", open_reader),
            patch.object(pressure, "endpoint", return_value="local"),
            patch.object(pressure, "usage", return_value="sample"),
            contextlib.redirect_stdout(io.StringIO()),
        ):
            await pressure.measure(
                "trial",
                pressure.LocalDatabase(Path(home), "db", ""),
                clients=2,
                rounds=2,
                concurrent_start=False,
                cases=[("term", {"query": "meter"})],
                inspections=True,
                reference="reference",
            )
        return calls

    async def test_compares_once_after_load_on_the_same_store_without_reusing_handles(
        self,
    ):
        calls = await self.compare({})
        self.assertEqual([x[0] for x in calls], ["trial"] * 4 + ["reference"])
        self.assertEqual({x[1] for x in calls}, {"local"})
        self.assertEqual(calls[-1][2:], calls[0][2:])
        self.assertNotIn("snapshot", calls[-1][3])

    async def test_different_identity_cannot_pass_on_equal_text(self):
        with self.assertRaisesRegex(AssertionError, "term.*reference"):
            await self.compare(
                {"items": [{"id": "other", "content": "Station inspection"}]}
            )

    async def test_dropped_continuation_is_a_semantic_difference(self):
        with self.assertRaisesRegex(AssertionError, "term.*reference"):
            await self.compare({"cursor": None})

    async def test_dropped_warning_cannot_pass_on_equal_items(self):
        with self.assertRaisesRegex(AssertionError, "term.*reference"):
            await self.compare({"limitations": ["selection_limit"]})

    async def test_a_timeout_identifies_the_reference_and_its_case(self):
        with self.assertRaisesRegex(RuntimeError, r"reference.*term.*database_timeout"):
            await self.compare(RuntimeError("database_timeout"))
