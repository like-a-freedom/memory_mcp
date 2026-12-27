import unittest


def primary():
    return [
        {
            "project": i // 2,
            "block": i // 8 + 1,
            "metric": "ready",
            "decision": "listed_only" if i % 2 else "both",
            "both_read_directory": True,
        }
        for i in range(16)
    ]


class Decision(unittest.TestCase):
    def test_a_block_that_improves_only_one_project_blocks_replication(self):
        from draft_directory.report import replicated

        pairs = primary()
        pairs[8:] = [
            dict(p, decision="listed_only" if p["project"] == 5 else "both")
            for p in pairs[8:]
        ]
        self.assertFalse(replicated(pairs))

    def test_gain_without_directory_access_is_not_evidence(self):
        from draft_directory.report import replicated

        pairs = primary()
        pairs[1]["both_read_directory"] = False
        self.assertFalse(replicated(pairs))

    def test_one_missing_primary_pair_leaves_the_effect_unconfirmed(self):
        from draft_directory.report import replicated

        pairs = primary()
        pairs[0]["decision"] = "unresolved"
        self.assertFalse(replicated(pairs))

    def test_replication_is_independent_of_missing_control_grades(self):
        from draft_directory.report import replicated

        self.assertTrue(
            replicated(
                primary()
                + [{"metric": "control", "block": 1, "decision": "unresolved"}]
            )
        )
