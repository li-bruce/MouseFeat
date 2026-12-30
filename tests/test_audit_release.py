"""Offline checks for the privacy gate. Run with python -B tests/test_audit_release.py."""
from io import BytesIO
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
import audit_release as audit


class PrivacyGate(unittest.TestCase):
    def test_private_paths_even_if_force_added(self):
        for name in ("studio-api.json", "foo/STUDIO-API.json.bak", "sub/.env.local",
                     "a/credentials.json", "a/secret.yaml", "profiles/api.json",
                     "settings/model.local.toml", "a/b/private.key"):
            with self.subTest(name=name), self.assertRaises(SystemExit):
                audit.check_bytes(name, b"{}")

    def test_assignments_including_renamed_settings(self):
        sentinel = "rejected-" + "sample"
        for key in ("apiKey", "api_model", "reasoning_effort", "ProtectedKey", "ProtectedProfile", "Endpoint"):
            for encoding in ("utf-8", "utf-16"):
                data = json.dumps({key: sentinel}).encode(encoding)
                with self.subTest(key=key, encoding=encoding), self.assertRaises(SystemExit) as failed:
                    audit.check_bytes("innocent.json", data)
                self.assertNotIn(sentinel, str(failed.exception))
        with self.assertRaises(SystemExit):
            audit.check_bytes("notes.md", ("API_KEY" + "=" + sentinel).encode())

    def test_embedded_and_nested(self):
        host = "https://" + "nonexistent.invalid.domain"
        route = host + "/v1/" + "chat/completions"
        with self.assertRaises(SystemExit):
            audit.check_bytes("demo.exe", b"MZ\0" + route.encode("utf-16le"))
        data = BytesIO()
        with ZipFile(data, "w") as archive:
            archive.writestr("harmless.json", json.dumps({"Endpoint": host}))
        with self.assertRaises(SystemExit):
            audit.check_bytes("example.zip", data.getvalue())

    def test_generic_names_examples_and_pet_models(self):
        audit.check_bytes("demo.pet.json", json.dumps(dict([("model", "cat.glb")])).encode())
        audit.check_bytes("docs.md", b"Use API_KEY via the environment. Endpoint and Model are strings.")
        audit.check_bytes("test.cs", json.dumps({"Endpoint": "https://example.invalid/",
                                                "Model": "test-stub", "ProtectedKey": ""}).encode())

    def test_checks_exact_index_without_touching_user_repository(self):
        # A harmless unstaged replacement must not hide a bad staged blob.
        env = {k: v for k, v in os.environ.items() if not k.upper().startswith("GIT_")}
        with tempfile.TemporaryDirectory() as folder, patch.object(audit, "ROOT", Path(folder)), \
                patch.dict(os.environ, env, clear=True):
            subprocess.run(["git", "init", "-q"], cwd=folder, check=True)
            path = Path(folder) / "settings.json"
            path.write_text(json.dumps({"api" + "Key": "rejected-" + "sample"}))
            subprocess.run(["git", "add", "settings.json"], cwd=folder, check=True)
            path.write_text("{}")
            with self.assertRaisesRegex(SystemExit, "literal API parameters"):
                audit.check_git(audit.index_blobs(True))


if __name__ == "__main__":
    unittest.main()
