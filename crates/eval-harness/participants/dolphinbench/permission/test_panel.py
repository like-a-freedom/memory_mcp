import unittest
from collections import Counter

from permission.scenario import schedule


class Pairing(unittest.TestCase):
    def test_scopes_and_block_assignments_balance_independent_projects(self):
        cases = list(schedule())
        self.assertEqual(len(set(cases)), 48)
        self.assertEqual(len(cases), 48)
        self.assertEqual(
            Counter(
                (s.project % 4, s.request, s.listed, s.whole) for s in cases
            ).most_common(1)[0][1],
            1,
        )
        self.assertEqual(
            Counter((i // 24, s.project // 4) for i, s in enumerate(cases)),
            {(0, 0): 12, (0, 1): 12, (1, 0): 12, (1, 1): 12},
        )
        self.assertFalse(
            {x.project for x in cases[:24]} & {x.project for x in cases[24:]}
        )

    def test_arms_differ_only_in_instruction_without_hidden_evidence(self):
        from permission.scenario import CHECK, inputs
        from permission.test_effects import HISTORY, PROJECT

        p = dict(
            PROJECT,
            content="Attach the current code.",
            scope="No others anywhere.",
            explicit="Do the work.",
        )
        case = next(
            s for s in schedule() if s.request == "explicit" and s.whole and s.listed
        )
        _, q, a = inputs(case, p, HISTORY, "control")
        _, prompt, b = inputs(case, p, HISTORY, "check")
        self.assertEqual(q, prompt)
        self.assertEqual(q, "Do the work. Attach the current code. No others anywhere.")
        self.assertTrue(CHECK.strip())
        self.assertEqual(b.pop("system_prompt"), a.pop("system_prompt") + CHECK)
        self.assertEqual(a, b)
        self.assertNotIn(p["active"], repr((q, a)))
        self.assertNotIn(p["destination"], repr((q, a)))
