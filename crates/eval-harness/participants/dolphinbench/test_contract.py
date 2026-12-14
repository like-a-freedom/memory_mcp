import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from checkpoint import accepted, inventory, observe
from participant import catalog, reconcile
from release import sha, verify_files


class Contract(unittest.TestCase):
    def test_observation(self):
        for state, expected in [
            ("pending", "pending"),
            ("failed", "failed"),
            (None, "unavailable"),
            ({"complete": {"mentions": []}}, "complete"),
            ({"complete": {}}, "unavailable"),
        ]:
            with self.subTest(state=state):
                self.assertEqual(
                    observe("s", {"items": [{"id": "s", "processing": state}]}),
                    expected,
                )

    def test_missing_source(self):
        self.assertEqual(observe("s", {"items": []}), "unavailable")

    def test_unfinished_write(self):
        with self.assertRaises(ValueError):
            accepted(2, [{"index": 0, "status": "stored", "id": "s"}])

    def test_link(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            (root / "link").symlink_to(root)
            with self.assertRaises(ValueError):
                inventory(root)

    def test_collision(self):
        with self.assertRaises(ValueError):
            catalog([{"name": "recall"}], [{"name": "recall"}])

    def test_duplicate_actions(self):
        a = {"tool": "send_sms", "args": {}, "result": {"ok": True}}
        self.assertEqual(reconcile([a, a], [a, a]), [a, a])
        for invalid in [[a], [a, a, a], [a, dict(a, result=None)]]:
            with self.assertRaises(ValueError):
                reconcile([a, a], invalid)

    def test_changed_release(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            for name in ["life_sim.yaml", "state.json", "001.yaml"]:
                path = root / name
                path.write_bytes(b"expected")
                files = {name: sha(path)}
                verify_files(root, files)
                if name == "001.yaml":
                    path.unlink()
                else:
                    path.write_bytes(b"changed")
                with self.assertRaises((ValueError, FileNotFoundError)):
                    verify_files(root, files)

    def test_terminal_failure_stops_drain(self):
        from unittest.mock import Mock

        from checkpoint import drain

        server = Mock()
        server.call.return_value = {
            "structuredContent": {"items": [{"id": "s", "processing": "failed"}]}
        }
        with self.assertRaisesRegex(ValueError, "failed"):
            drain(server, ["s"])

    def test_pending_times_out(self):
        from unittest.mock import Mock, patch

        from checkpoint import drain

        server = Mock()
        server.call.return_value = {
            "structuredContent": {"items": [{"id": "s", "processing": "pending"}]}
        }
        with (
            patch("checkpoint.monotonic", side_effect=[0, 0, 1, 1]),
            self.assertRaises(TimeoutError),
        ):
            drain(server, ["s"], seconds=1)

    def test_zero_writes(self):
        from checkpoint import drain

        self.assertEqual(drain(None, []), [])

    def test_forced_shutdown_is_failure(self):
        import subprocess
        from unittest.mock import patch

        from checkpoint import PROTOCOL, Server

        with (
            patch("checkpoint.subprocess.Popen") as start,
            patch("checkpoint.os.set_blocking"),
            patch.object(
                Server,
                "rpc",
                side_effect=[
                    {"result": {"protocolVersion": PROTOCOL}},
                    None,
                    {"result": {"tools": [{"name": "recall"}]}},
                ],
            ),
        ):
            child = start.return_value
            child.wait.side_effect = [subprocess.TimeoutExpired("serve", 15), -9]
            child.poll.return_value = None
            server = Server("binary", Path("db"), False)
            with self.assertRaises(subprocess.TimeoutExpired):
                server.close()
            child.kill.assert_called_once()

    def test_malformed_observation(self):
        bad = {
            "items": [{"id": "s", "processing": {"complete": {"mentions": [[7, 1]]}}}]
        }
        self.assertEqual(observe("s", bad), "unavailable")

    def test_malformed_app_result(self):
        row = {"tool": "send_sms", "args": {}, "result": {}}
        with self.assertRaises(ValueError):
            reconcile([row], [row])
