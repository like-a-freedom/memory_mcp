"""Public search inputs and independent evidence for the three paths."""

import os
import unittest

from replay_evidence import workspace_version


class Requests(unittest.TestCase):
    def test_only_the_spoken_role_replaces_the_second_topic(self):
        from binding.owner_first import request

        q = request("Loft", ("glass", "lead"), ["shipping"], {"shipping": "delivery"})
        self.assertEqual(
            q,
            {
                "target": "Loft",
                "scope": "delivery",
                "roles": ["shipping"],
                "hints": "glass lead",
                "role_hints": "glass shipping",
            },
        )

    def test_multiple_candidates_cannot_supply_a_role_for_either_search(self):
        from binding.owner_first import request

        q = request("Loft", ("glass", "lead"), ["shipping", "intake"], {})
        self.assertEqual((q["scope"], q["role_hints"]), (None, "glass lead"))


class Openings(unittest.TestCase):
    def test_only_the_opening_that_found_the_transfer_can_query_the_new_team(self):
        from binding.paths import explore
        from binding.test_paths import REQUEST
        from binding.test_report import hit

        new = "[Port | evening | via | Violet | 2 | final]"
        ref = hit("a", "b")["page"]
        ref["items"][1]["content"] = new
        calls = []

        def read(args):
            calls.append((args["query"], args.get("hints")))
            items = {"depot rota": [0], "depot evening": [1], None: []}
            visible = [ref["items"][i] for i in items[args.get("hints")]]
            return {"args": args, "page": dict(ref, items=visible), "us": 5}

        paths = explore(
            dict(REQUEST, role_hints="depot evening"), ref, read, lookup_first=True
        )
        self.assertEqual(
            calls,
            [
                ("Port", "depot evening"),
                ("Port Violet", None),
                ("Port", "depot rota"),
                ("Port Umber", None),
            ],
        )
        self.assertEqual([len(p) for p in paths], [1, 2, 2])

    def test_equal_followups_are_read_once_and_charged_to_both_lookups(self):
        from binding.paths import explore
        from binding.test_paths import REQUEST
        from binding.test_report import hit

        ref = hit("a")["page"]
        calls = []

        def read(args):
            calls.append(args["query"])
            return {"args": args, "page": ref, "us": 11}

        _, topic, role = explore(
            dict(REQUEST, role_hints="depot evening"), ref, read, lookup_first=False
        )
        self.assertEqual(calls, ["Port", "Port Umber", "Port"])
        self.assertEqual((topic[1]["us"], role[1]["us"]), (11, 11))

    def test_unknown_role_never_borrows_a_team_from_one_visible_row(self):
        from binding.owner_first import request
        from binding.paths import explore
        from binding.test_report import hit

        ref = hit("a", "b")["page"]
        calls = []

        def read(args):
            calls.append(args)
            return {"args": args, "page": ref, "us": 11}

        paths = explore(
            request("Port", ("night", "rota"), [], {}), ref, read, lookup_first=False
        )
        self.assertEqual(len(calls), 1)
        self.assertEqual([len(path) for path in paths], [1, 1, 1])


class Material(unittest.TestCase):
    def test_early_transfer_arrives_before_the_old_assignment_without_topic_terms(self):
        from binding.owner_first import material
        from binding.test_panel import first_family

        story, key = material(
            dict(first_family(), alias="meal", extra="parking"),
            "early",
            False,
            answer=("transfer", "alternate", "other"),
        )
        self.assertEqual(
            story["texts"][:2],
            [
                "Rain [Dock | Ochre | use | Stand D | 1 | final]",
                "Rain [Dock | lunch | via | Ochre | 2 | final]",
            ],
        )
        self.assertEqual(key["value"], "Stand D")
        self.assertEqual(story["requests"][1]["role_hints"], "tickets meal")

    def test_complete_register_yields_a_citable_answer_only_for_settled_requests(self):
        from collections import Counter

        from binding import owner_first
        from binding.run import schedule
        from binding.test_paths import page
        from read_choice.assess import assess
        from read_choice.reader import decide

        def verdict(q, notes, key):
            p = page(*notes)
            p["source_offset"] = 0
            texts = {r["id"]: r["content"] for r in p["items"]}
            choice = decide(q, [p])
            evidence = assess([p], texts, key, choice)
            return evidence["verified"], evidence["unsupported"], bool(key["value"])

        outcomes = Counter(
            verdict(q, story["texts"], key)
            for meta, story, key, _ in schedule(owner_first)
            for q in story["requests"]
        )
        self.assertEqual(outcomes, {(1, 0, True): 256, (0, 0, False): 128})


@unittest.skipUnless(os.environ.get("MEMORY_MCP_BINARY"), "requires local server")
class Stdio(unittest.TestCase):
    def test_newer_exception_for_another_role_competes_without_replacing_the_answer(
        self,
    ):
        from pathlib import Path

        from binding.capture import collect, replay
        from binding.owner_first import material
        from binding.report import compare
        from binding.test_panel import first_family

        story, key = material(
            dict(first_family(), alias="meal", extra="parking"),
            "exception",
            False,
            answer=("link", "initial", "initial"),
        )
        session = collect(Path(os.environ["MEMORY_MCP_BINARY"]), story, False, False)
        texts, triples = replay(session, story, False, False)
        role = compare(story["requests"][0], texts, key, triples[0])[2]
        self.assertIn("B", role["opening"])
        self.assertEqual((role["value"], role["verified"]), ("Stand B", 1))

    def test_scoped_openings_can_lead_to_different_owners_in_a_single_store(self):
        from pathlib import Path

        from binding.capture import collect, replay
        from binding.owner_first import material
        from binding.test_panel import first_family

        story, key = material(
            dict(first_family(), alias="meal", extra="parking"),
            "separate",
            False,
            answer=("transfer", "alternate", "other"),
        )
        session = collect(Path(os.environ["MEMORY_MCP_BINARY"]), story, True, True)
        texts, triples = replay(session, story, True, True)
        _, topic, role = triples[0]
        self.assertEqual(
            (topic[-1]["args"]["query"], role[-1]["args"]["query"]),
            ("Dock Amber", "Dock Ochre"),
        )
        self.assertEqual(len(texts), 6)
        self.assertEqual(
            key["assignment"], "[Dock | Ochre | use | Stand D | 1 | final]"
        )


class Evidence(unittest.TestCase):
    def test_only_a_previously_unseen_final_destination_counts_as_recovered(self):
        from binding.report import compare
        from binding.test_paths import REQUEST
        from binding.test_report import KEY, TEXTS, hit

        q = dict(REQUEST, role_hints="depot evening")
        key = dict(KEY, team="Umber")
        rows = compare(
            q,
            TEXTS,
            key,
            ([hit("a", "b")], [hit("a", "b"), hit("c")], [hit("a", "c"), hit("c")]),
        )
        self.assertEqual(
            [
                (
                    r["arm"],
                    r["current_opening"],
                    r["recovered_destination"],
                    r["verified"],
                )
                for r in rows
            ],
            [("page", 1, 0, 0), ("topic", 1, 1, 1), ("role", 1, 0, 1)],
        )

    def test_loss_against_topic_is_visible_even_when_page_was_already_wrong(self):
        from binding.report import compare
        from binding.test_paths import REQUEST
        from binding.test_report import KEY, TEXTS, hit

        q = dict(REQUEST, role_hints="depot evening")
        key = dict(KEY, team="Umber")
        stale = [hit("a", "b")]
        rows = compare(q, TEXTS, key, (stale, [*stale, hit("c")], stale))
        role = rows[2]
        self.assertEqual(rows[0]["vs_topic_lost"], 1)
        self.assertEqual(
            (
                role["lost"],
                role["vs_topic_lost"],
                role["vs_topic_displaced_destination"],
                role["vs_topic_new_unsupported"],
            ),
            (0, 1, 1, 1),
        )

    def test_gains_in_both_blocks_do_not_offset_one_new_unsupported_choice(self):
        from binding.report import summary

        rows = [
            {
                "block": b,
                "history": b * 10 + i,
                "arm": arm,
                "mirror": m,
                "question": q,
                "us": 10,
                "bytes": 100,
                "calls": 2,
                "lost": 0,
                "new_unsupported": 0,
                "vs_topic_lost": 0,
                "vs_topic_new_unsupported": int(
                    b == 1 and i == 1 and arm == "role" and m and q
                ),
                "verified": int(i == 0 and arm == "role"),
            }
            for b in (1, 2)
            for i in (0, 1)
            for m in (False, True)
            for q in (0, 1)
            for arm in ("page", "topic", "role")
        ]
        _, result = summary(rows, owner_first=True)
        self.assertEqual(
            (result["replicated"], result["safe"], result["eligible"]),
            (True, False, False),
        )


class Replay(unittest.TestCase):
    def capture_report(self):
        from contextlib import redirect_stdout
        from io import StringIO
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from unittest.mock import patch

        from binding.run import run
        from binding.test_run import empty_openings
        from release import sha

        root = Path(self.enterContext(TemporaryDirectory()))
        binary = root / "server"
        binary.write_bytes(b"fixture")
        registered = sha(binary)
        out = root / "report"

        def capture(server, story, mirror, first):
            session = empty_openings(server, story, mirror, first)
            reads = []
            for n, record in enumerate(session["reads"]):
                idx = 1 - n if mirror else n
                hints = story["requests"][idx]["role_hints"]
                role = dict(record, args=dict(record["args"], hints=hints))
                if role == record:
                    reads.append(record)
                else:
                    reads.extend(
                        [role, record] if first != bool(idx) else [record, role]
                    )
            return dict(session, reads=reads)

        with (
            patch("binding.run.collect", side_effect=capture),
            patch(
                "replay_evidence.subprocess.check_output",
                return_value=f"memory_mcp {workspace_version()}",
            ),
            redirect_stdout(StringIO()),
        ):
            result = run(out, binary, owner_first=True, server_sha256=registered)
        return out, result

    def test_empty_openings_stay_in_the_frozen_denominator_and_replay_offline(self):
        import csv

        from binding.run import run

        out, result = self.capture_report()
        self.assertEqual(run(out, owner_first=True), result)
        self.assertFalse(result["eligible"])
        with (out / "results.csv").open() as stream:
            rows = list(csv.DictReader(stream))
        self.assertEqual(len(rows), 1152)
        self.assertEqual({r["label_trust"] for r in rows}, {"weak"})
        self.assertEqual({r["corpus"] for r in rows}, {result["corpus"]})
        self.assertEqual(sum(int(r["unnecessary"]) for r in rows), 768)
        with (out / "by-request.csv").open() as stream:
            groups = list(csv.DictReader(stream))
        self.assertEqual(len(groups), 48)
        unspecified = [r for r in groups if r["wording"] == "unspecified"]
        self.assertEqual(
            {(r["safe_abstain"], r["calls"], r["p95_us"]) for r in unspecified},
            {("8", "8", "11")},
        )

    def test_replay_rejects_another_predeclared_build(self):
        from binding.run import run

        out, _ = self.capture_report()
        with self.assertRaisesRegex(ValueError, "binary"):
            run(out, owner_first=True, server_sha256="0" * 64)

    def test_offline_replay_rejects_a_changed_manifest_even_without_an_external_pin(
        self,
    ):
        import json

        from binding.run import run

        out, _ = self.capture_report()
        manifest = out / "manifest.json"
        data = json.loads(manifest.read_bytes())
        data["server"] = "0" * 64
        manifest.write_text(json.dumps(data))
        with self.assertRaisesRegex(ValueError, "binary"):
            run(out, owner_first=True)

    def test_missing_registration_does_not_turn_a_new_run_into_a_historical_one(self):
        from binding.run import run

        out, _ = self.capture_report()
        (out / "server.json").unlink()
        with self.assertRaisesRegex(ValueError, "registration"):
            run(out, owner_first=True)

    def test_another_binary_cannot_start_a_registered_capture(self):
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from unittest.mock import patch

        from binding.run import run

        root = Path(self.enterContext(TemporaryDirectory()))
        binary = root / "server"
        binary.write_bytes(b"other build")
        with (
            patch(
                "binding.run.collect", side_effect=AssertionError("unexpected store")
            ),
            patch(
                "replay_evidence.subprocess.check_output",
                return_value=f"memory_mcp {workspace_version()}",
            ),
            self.assertRaisesRegex(ValueError, "binary"),
        ):
            run(root / "rejected", binary, owner_first=True, server_sha256="0" * 64)
