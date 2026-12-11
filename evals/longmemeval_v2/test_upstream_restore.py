import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest


def build_shared_memory(root, questions, content, *, haystack=None, formation_method="whole-trajectory-v1"):
    from evals.longmemeval_v2.build_preflight import run_shared_build

    trajectory_id = "synthetic-trajectory"
    inputs = {
        "questions": [
            {
                "id": question_id, "question_type": "static-environment",
                "question": question, "answer": "tea",
                "eval_function": "norm_phrase_set_match",
            }
            for question_id, question in questions.items()
        ],
        "haystack": haystack if haystack is not None else {
            question_id: [trajectory_id] for question_id in questions
        },
        "trajectories": [{"id": trajectory_id, "content": content}],
    }
    for name, payload in inputs.items():
        (root / f"{name}.json").write_text(json.dumps(payload), encoding="utf-8")
    return run_shared_build(
        domain="web", questions=root / "questions.json",
        haystack=root / "haystack.json", trajectories=root / "trajectories.json",
        binary=Path(os.environ["LONGMEMEVAL_V2_RESTORE_SMOKE_BINARY"]),
        output=root / "build", formation_method=formation_method,
    )


@unittest.skipUnless(
    os.getenv("LONGMEMEVAL_V2_RESTORE_SMOKE_BINARY"),
    "requires pinned upstream checkout on PYTHONPATH and a native product binary",
)
class UpstreamRestoreTests(unittest.TestCase):
    def test_pinned_launcher_registers_backend_and_forwards_upstream_arguments(self):
        project = Path(__file__).resolve().parents[2]
        with TemporaryDirectory() as directory:
            root = Path(directory)
            for name, value in {
                "questions": [{"id": "q", "question": "Which drink?", "question_type": "static-environment",
                               "answer": "tea", "eval_function": "norm_phrase_set_match"}],
                "haystack": {"q": ["history"]},
                "trajectories": [{"id": "history", "content": "I prefer tea."}],
                "config": {"memory_type": "memory_mcp", "memory_params": {
                    "binary": os.environ["LONGMEMEVAL_V2_RESTORE_SMOKE_BINARY"],
                    "db_path": str(root / "store")}},
            }.items():
                (root / f"{name}.json").write_text(json.dumps(value))
            output = root / "run"
            environment = dict(os.environ, PATH=str(Path(sys.executable).parent) + os.pathsep + os.environ["PATH"])
            run = subprocess.run([
                "bash", str(project / "evals/longmemeval_v2/run_pinned.sh"), "--upstream",
                "--domain", "web", "--questions-path", "questions.json",
                "--haystack-path", "haystack.json", "--trajectories-path", "trajectories.json",
                "--memory-config-path", "config.json", "--output-dir", "run",
                "--save-memory", "--skip-evaluation",
            ], cwd=root, capture_output=True, text=True, timeout=120, env=environment)
            self.assertEqual(run.returncode, 0, run.stderr)
            self.assertTrue((output / "memory_state/store").is_dir())
            self.assertFalse((output / "aggregated_metrics.json").exists())

    def test_saved_store_reopens_after_original_store_moves(self):
        from memory_modules.memory import load_memory

        with TemporaryDirectory() as directory:
            root = Path(directory)
            original = root / "build" / "working-store"
            status = build_shared_memory(root, {"question-a": "What do I prefer?"}, "I prefer tea")
            self.assertEqual(status, 0)
            report = json.loads((root / "build" / "build-coverage.json").read_text())
            self.assertEqual(report["build_status"], "saved")
            self.assertEqual(report["affected_case_ids"], [])
            self.assertEqual(report["scored_case_count"], 0)
            self.assertEqual(report["official_metrics_status"], "unavailable")
            snapshot = root / "build" / "memory_state"
            original.rename(root / "moved")

            restored = load_memory(snapshot)
            self.addCleanup(restored._restored_store.cleanup)
            queries = ("What do I prefer?", "Which drink do I prefer?")
            forward = {query: restored.query(query) for query in queries}
            backward = {query: restored.query(query) for query in reversed(queries)}

            self.assertEqual(forward, backward)
            self.assertTrue(any("tea" in item["value"].lower() for item in forward[queries[0]]))
            self.assertNotEqual(Path(restored.db_path), original)
            self.assertFalse(original.exists())

    def test_retry_after_restart_preserves_the_retrieved_context(self):
        from evals.longmemeval_v2.memory_mcp_backend import MemoryMcpBackend

        with TemporaryDirectory() as directory:
            params = {
                "binary": os.environ["LONGMEMEVAL_V2_RESTORE_SMOKE_BINARY"],
                "db_path": directory,
            }
            trajectory = {"id": "synthetic-trajectory", "content": "I prefer tea"}
            first = MemoryMcpBackend(params)
            first.insert(trajectory)
            before = first.query("What do I prefer?")

            restarted = MemoryMcpBackend(params)
            restarted.insert(trajectory)
            after = restarted.query("What do I prefer?")

            self.assertTrue(any("tea" in item["value"].lower() for item in before))
            self.assertEqual(after, before)

    def test_shared_build_extraction_failure_aborts_before_successful_reads(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            questions = {"question-a": "What do I prefer?", "question-b": "Which drink?"}

            status = build_shared_memory(root, questions, "x" * 1_048_577)

            self.assertEqual(status, 1)
            output = root / "build"
            report = json.loads((output / "build-coverage.json").read_text())
            self.assertEqual(report["failed_step"], "extract")
            self.assertEqual(report["affected_case_ids"], ["question-a", "question-b"])
            self.assertEqual(report["scored_case_count"], 0)
            self.assertEqual(report["official_metrics_status"], "unavailable")
            self.assertFalse((output / "memory_state" / "store").exists())
            self.assertFalse((output / "prompt_rows.jsonl").exists())
            self.assertFalse((output / "per_question.jsonl").exists())
            self.assertFalse((output / "aggregated_metrics.json").exists())


    def test_rejects_different_haystack_order_before_creating_output(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            with self.assertRaisesRegex(ValueError, "shared nonempty ordered haystack"):
                build_shared_memory(
                    root, {"a": "What?", "b": "Which?"}, "I prefer tea",
                    haystack={"a": ["first", "second"], "b": ["second", "first"]},
                )
            self.assertFalse((root / "build").exists())


    def test_segmented_method_recovers_evidence_after_the_anno_limit(self):
        from memory_modules.memory import load_memory

        with TemporaryDirectory() as directory:
            root = Path(directory)
            status = build_shared_memory(
                root, {"a": "What do I prefer?"}, "\n" * 524_288 + "I prefer tea.",
                formation_method="ordered-segments-v1",
            )
            self.assertEqual(status, 0)
            output = root / "build"
            report = json.loads((output / "build-coverage.json").read_text())
            self.assertEqual(report["formation_method"], "ordered-segments-v1")
            self.assertEqual(report["build_status"], "saved")
            restored = load_memory(output / "memory_state")
            self.addCleanup(restored._restored_store.cleanup)
            self.assertTrue(any(
                "tea" in item["value"].lower() for item in restored.query("What do I prefer?")
            ))
