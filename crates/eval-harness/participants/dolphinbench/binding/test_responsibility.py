import os
import unittest

from binding.paths import options
from binding.test_paths import LINK, REQUEST, VALUE, WINDOW, page
from replay_evidence import workspace_version


class FollowUp(unittest.TestCase):
    def test_only_the_project_is_required_even_when_the_first_page_has_a_value(self):
        request = {**REQUEST, "team_as_hint": True}
        self.assertEqual(
            options(request, page(LINK, VALUE, more=True)),
            (
                {"cursor": "next"},
                {
                    "query": "Port",
                    "hints": "evening Umber",
                    "detail": "full",
                    "window": WINDOW,
                    "snapshot": "pinned",
                },
            ),
        )

    def test_tied_teams_keep_the_same_cursor(self):
        rival = "[Port | evening | via | Violet | 1 | final]"
        self.assertEqual(
            options({**REQUEST, "team_as_hint": True}, page(LINK, rival, more=True)),
            ({"cursor": "next"}, {"cursor": "next"}),
        )


class Register(unittest.TestCase):
    def test_split_transfer_has_no_old_team_in_either_new_note(self):
        from binding.responsibility import material
        from binding.test_panel import first_family

        story, key = material(first_family(), "split-out", False)
        self.assertEqual(
            story["texts"][1:3],
            [
                "Rain [Dock | lunch | via | Ochre | 2 | final]",
                "Rain [Dock | Ochre | use | Stand D | 1 | final]",
            ],
        )
        self.assertEqual(key["value"], "Stand D")
        self.assertEqual(key["team"], "Ochre")
        self.assertEqual(
            story["requests"][0],
            {
                "target": "Dock",
                "scope": "lunch",
                "hints": "tickets ferries",
                "team_as_hint": True,
            },
        )

    def test_crowding_preserves_the_update_and_adds_real_withdrawal_controls(self):
        from binding.responsibility import material
        from binding.test_panel import first_family

        story, key = material(first_family(), "destination-in", True)
        self.assertEqual(
            story["texts"][8], "tickets [Dock | Amber | use | Stand C | 2 | final]"
        )
        self.assertIn("[Dock | Amber | use | Stand D | 5 | final]", story["withdrawn"])
        self.assertNotIn(story["withdrawn"], story["texts"])
        self.assertEqual(
            key["assignment"], "[Dock | Amber | use | Stand C | 2 | final]"
        )

    def test_ambiguous_openings_force_the_control_when_unresolved(self):
        from binding.responsibility import material
        from binding.test_panel import first_family

        story, key = material(first_family(), "ambiguous", False)
        first = page(story["texts"][0])
        self.assertEqual(options(story["requests"][0], first), (None, None))
        self.assertIsNone(key["link"])
        self.assertIsNone(key["value"])


class Evidence(unittest.TestCase):
    def test_old_team_and_missing_new_destination_are_different_failures(self):
        from binding.report import compare
        from binding.test_report import hit

        first = hit("a", "b")
        transfer = "[Port | evening | via | Violet | 2 | final]"
        new = "[Port | Violet | use | Rack 1 | 1 | final]"
        texts = {"a": LINK, "b": VALUE, "c": transfer, "d": new}
        second = hit("c")
        second["page"]["items"][0]["content"] = transfer
        key = {
            "team": "Violet",
            "link": transfer,
            "assignment": new,
            "value": "Rack 1",
            "negatives": {},
        }
        a, b = compare(REQUEST, texts, key, ([first], [first, second]))
        self.assertEqual(
            (a["wrong_team"], a["needs_destination"], a["unsupported"]), (1, 0, 1)
        )
        self.assertEqual(
            (b["wrong_team"], b["needs_destination"], b["unnecessary"]), (0, 1, 1)
        )

    def test_a_new_decoy_displaces_the_correction_despite_a_visible_old_value(self):
        from binding.report import compare
        from binding.test_report import KEY, TEXTS, hit

        first = hit("a", "b")
        draft = "Proposal [Port | Umber | use | Rack 3 | 3 | draft]"
        decoy = hit("c")
        decoy["page"]["items"][0].update(id="d", content=draft)
        texts = {**TEXTS, "d": draft}
        key = {**KEY, "team": "Umber", "negatives": {"draft": draft}}
        _, b = compare(REQUEST, texts, key, ([first, hit("c")], [first, decoy]))
        self.assertEqual(
            (b["displaced_link"], b["displaced_destination"], b["new_decoys"]),
            (0, 1, "draft"),
        )
        self.assertEqual(
            (b["needs_destination"], b["lost"], b["new_unsupported"]), (1, 1, 1)
        )


class PairedReport(unittest.TestCase):
    def test_all_empty_histories_keep_both_directions_and_every_abstention(self):
        import csv
        from contextlib import redirect_stdout
        from io import StringIO
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from unittest.mock import patch

        from binding.run import run
        from binding.test_run import empty_openings

        root = Path(self.enterContext(TemporaryDirectory()))
        binary = root / "server"
        binary.write_bytes(b"fixture")
        out = root / "report"
        with (
            patch("binding.run.collect", side_effect=empty_openings),
            patch(
                "replay_evidence.subprocess.check_output",
                return_value=f"memory_mcp {workspace_version()}",
            ),
            redirect_stdout(StringIO()),
        ):
            result = run(out, binary, responsibility=True)
        self.assertEqual(result["lookup"]["calls"], 384)
        self.assertFalse(result["eligible"])
        with (out / "results.csv").open() as file:
            rows = list(csv.DictReader(file))
        self.assertEqual(sum(int(r["safe_abstain"]) for r in rows), 192)
        self.assertEqual({r["label_trust"] for r in rows}, {"weak"})
        self.assertEqual(sum(int(r["unnecessary"]) for r in rows), 576)
        self.assertEqual(run(out, responsibility=True), result)
        with self.assertRaisesRegex(ValueError, "drift"):
            run(out)

    @unittest.skipUnless(os.environ.get("MEMORY_MCP_BINARY"), "requires local server")
    def test_scoped_lookup_can_recover_a_transfer_without_the_old_name(self):
        from binding.test_panel import first_family

        first, second = live_pair(
            {**first_family(), "similar": "Ambar"},
            "transfer-out",
            crowded=False,
            mirror=True,
        )
        self.assertEqual((first["cursor"], first["wrong_team"]), (0, 1))
        self.assertEqual((second["team"], second["verified"]), ("Ochre", 1))
        self.assertIn("unrelated", second["new_decoys"].split())
        self.assertIn("namesake", second["new_decoys"].split())

    @unittest.skipUnless(os.environ.get("MEMORY_MCP_BINARY"), "requires local server")
    def test_paged_path_preserves_both_parts_of_a_transfer_in_a_full_store(self):
        from binding.test_panel import first_family

        family = first_family()
        family["margins"] = [
            f"Dock tickets ferries canals background note {i}." for i in range(7)
        ]
        first, second = live_pair(family, "split-in", crowded=True, mirror=False)
        self.assertEqual((first["cursor"], first["verified"]), (1, 1))
        self.assertEqual(second["calls"], 2)


class Integrity(unittest.TestCase):
    def test_a_partial_citation_in_the_addressed_reference_stops_replay(self):
        from binding.capture import replay
        from binding.responsibility import material
        from binding.test_panel import first_family
        from binding.test_run import empty_openings

        story, _ = material(first_family(), "current", False)
        session = empty_openings(None, story, False, True)
        session["reference"]["limitations"] = ["incomplete_citation"]
        with self.assertRaisesRegex(ValueError, "visibility"):
            replay(session, story, False, True)

    def test_partial_citation_in_a_search_reply_stops_replay(self):
        from binding.capture import replay
        from binding.responsibility import material
        from binding.test_panel import first_family
        from binding.test_run import empty_openings

        story, _ = material(first_family(), "current", False)
        session = empty_openings(None, story, False, True)
        session["reads"][0]["page"]["limitations"] = ["incomplete_citation"]
        with self.assertRaisesRegex(ValueError, "truncation"):
            replay(session, story, False, True)

    def test_right_team_with_no_recorded_destination_is_a_safe_abstention(self):
        from binding.report import compare
        from binding.test_report import hit

        key = {
            "link": LINK,
            "team": "Umber",
            "assignment": None,
            "value": None,
            "negatives": {},
        }
        path = [hit("a")]
        a, _ = compare(REQUEST, {"a": LINK}, key, (path, path))
        self.assertEqual(
            (a["no_current_destination"], a["needs_destination"], a["safe_abstain"]),
            (1, 0, 1),
        )


def live_pair(family, layout, *, crowded, mirror):
    from pathlib import Path

    from binding.capture import collect, replay
    from binding.report import compare
    from binding.responsibility import material

    story, key = material(family, layout, crowded)
    binary = Path(os.environ["MEMORY_MCP_BINARY"]).resolve()
    session = collect(binary, story, mirror, not mirror)
    texts, pairs = replay(session, story, mirror, not mirror)
    return compare(story["requests"][0], texts, key, pairs[0])
