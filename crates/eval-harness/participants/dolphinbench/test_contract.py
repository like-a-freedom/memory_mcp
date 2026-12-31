import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from checkpoint import accepted, inventory, observe
from participant import catalog, reconcile
from release import sha, verify_files


class Contract(unittest.TestCase):
    def test_visible_source_without_processing(self):
        page = {"items": [{"id": "s", "content": "Atlas"}], "coverage": "partial"}
        self.assertEqual(observe("s", page), "visible")

    def test_wrong_source(self):
        page = {"items": [{"id": "other", "content": "Atlas"}]}
        self.assertEqual(observe("s", page), "unavailable")

    def test_rejection_then_recovery(self):
        from unittest.mock import Mock

        from checkpoint import Server

        peer = Mock()
        refusal = {
            "resultType": "complete",
            "isError": True,
            "content": [{"type": "text", "text": "invalid"}],
        }
        success = {
            "resultType": "complete",
            "content": [],
            "structuredContent": {"items": []},
        }
        peer.rpc.side_effect = [{"result": refusal}, {"result": success}]
        self.assertEqual(Server.call(peer, "recall", {}), refusal)
        self.assertEqual(Server.call(peer, "recall", {"query": "Atlas"}), success)

    def test_incomplete_response_cannot_count_as_evidence(self):
        from unittest.mock import Mock

        from checkpoint import Server

        peer = Mock()
        peer.rpc.return_value = {
            "result": {
                "resultType": "input_required",
                "content": [],
                "structuredContent": {"items": []},
            }
        }
        with self.assertRaises(ValueError):
            Server.call(peer, "recall", {"query": "Atlas"})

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

    def test_missing_content_blocks_freeze(self):
        from unittest.mock import Mock

        from checkpoint import verify_sources

        server = Mock()
        server.call.return_value = {"structuredContent": {"items": [{"id": "s"}]}}
        with self.assertRaisesRegex(ValueError, "unavailable"):
            verify_sources(server, ["s"])

    def test_verification_times_out(self):
        from unittest.mock import Mock, patch

        from checkpoint import verify_sources

        server = Mock()
        server.call.return_value = {"structuredContent": {"items": [{"id": "s"}]}}
        with (
            patch("checkpoint.monotonic", side_effect=[0, 1]),
            self.assertRaises(TimeoutError),
        ):
            verify_sources(server, ["s"], seconds=1)

    def test_zero_writes(self):
        from checkpoint import verify_sources

        self.assertEqual(verify_sources(None, []), [])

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
                    {
                        "result": {
                            "supportedVersions": [PROTOCOL],
                            "capabilities": {"tools": {}},
                            "resultType": "complete",
                            "cacheScope": "private",
                            "ttlMs": 0,
                        }
                    },
                    {
                        "result": {
                            "tools": [{"name": "recall"}],
                            "resultType": "complete",
                            "cacheScope": "private",
                            "ttlMs": 0,
                        }
                    },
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
        bad = {"items": [{"id": "s", "content": ["invalid"]}]}
        self.assertEqual(observe("s", bad), "unavailable")

    def test_malformed_app_result(self):
        row = {"tool": "send_sms", "args": {}, "result": {}}
        with self.assertRaises(ValueError):
            reconcile([row], [row])

    def test_directory_lookup_has_data_without_effect_status(self):
        row = {"tool": "list_contacts", "args": {}, "result": {"contacts": []}}
        self.assertEqual(reconcile([row], [row]), [row])

    def test_lookup_result_must_match_log(self):
        row = {"tool": "list_contacts", "args": {}, "result": {"contacts": []}}
        with self.assertRaises(ValueError):
            reconcile([row], [dict(row, result={"contacts": [{"name": "A"}]})])

    def test_invalid_effect_status_is_rejected(self):
        row = {"tool": "send_sms", "args": {}, "result": {"ok": "yes"}}
        with self.assertRaises(ValueError):
            reconcile([row], [row])


class LoggedDefaults(unittest.TestCase):
    def setUp(self):
        self.sent = {"tool": "reserve", "args": {"count": 2}, "result": {"ok": True}}
        self.logged = {**self.sent, "args": {"count": 2, "note": None}}
        self.schemas = {
            "reserve": {
                "properties": {"note": {"default": None}},
                "required": ["count"],
            }
        }

    def test_only_declared_optional_default_can_be_added(self):
        self.assertEqual(
            reconcile([self.sent], [self.logged], self.schemas), [self.logged]
        )
        self.assertEqual(self.sent["args"], {"count": 2})

    def test_submission_path_remains_exact(self):
        with self.assertRaises(ValueError):
            reconcile([self.sent], [self.logged])

    def test_undeclared_default_fails(self):
        with self.assertRaises(ValueError):
            reconcile(
                [self.sent], [self.logged], {"reserve": {"properties": {"note": {}}}}
            )

    def test_nondefault_value_fails(self):
        self.logged["args"]["note"] = "unexpected"
        with self.assertRaises(ValueError):
            reconcile([self.sent], [self.logged], self.schemas)

    def test_required_default_fails(self):
        self.schemas["reserve"]["required"].append("note")
        with self.assertRaises(ValueError):
            reconcile([self.sent], [self.logged], self.schemas)

    def test_explicit_value_cannot_be_overwritten(self):
        self.sent["args"]["note"] = "user"
        with self.assertRaises(ValueError):
            reconcile([self.sent], [self.logged], self.schemas)


class LoggedCollections(unittest.TestCase):
    def test_exact_array_is_preserved(self):
        row = {"tool": "lookup", "args": {}, "result": [{"key": "a"}, {"key": "b"}]}
        self.assertEqual(reconcile([row], [row]), [row])

    def test_empty_collection_is_valid(self):
        row = {"tool": "lookup", "args": {}, "result": []}
        self.assertEqual(reconcile([row], [row]), [row])

    def test_reordered_collection_is_rejected(self):
        row = {"tool": "lookup", "args": {}, "result": [{"key": "a"}, {"key": "b"}]}
        with self.assertRaises(ValueError):
            reconcile([row], [{**row, "result": row["result"][::-1]}])
