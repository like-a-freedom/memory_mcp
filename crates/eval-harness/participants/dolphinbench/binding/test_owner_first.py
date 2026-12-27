"""Public search inputs and independent evidence for the three paths."""

import os
import unittest


class Requests(unittest.TestCase):
    def test_only_the_spoken_role_replaces_the_second_topic(self):
        from binding.owner_first import request

        q = request("Loft", ("glass", "lead"), ["shipping"], {"shipping": "delivery"})
        self.assertEqual(
            q,
            {
                "target": "Loft",
                "scope": "delivery",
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
            dict(first_family(), alias="meal", extra="parking"), "early", False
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
    def test_scoped_openings_can_lead_to_different_owners_in_a_single_store(self):
        from pathlib import Path

        from binding.capture import collect, replay
        from binding.owner_first import material
        from binding.test_panel import first_family

        story, key = material(
            dict(first_family(), alias="meal", extra="parking"), "separate", False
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
