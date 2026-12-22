"""Run with python3 -B -m unittest discover -s docker."""

import json
from pathlib import Path
import shutil
import tempfile
import unittest
from unittest.mock import patch

import manage


class LocalDeploymentTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.directory = self.root / "gallery deployment"
        self.env = self.root / ".env"
        self.env.write_text(f'DEPLOY_PATH="{self.directory}"\nHOST_PORT=15673\n')
        self.version = self.root / "version.json"
        self.version.write_text(json.dumps({"version": "4.1.0-beta.2"}))
        (self.root / "docker").mkdir()
        shutil.copy(manage.ROOT / "docker/compose.yaml.in", self.root / "docker")
        root = patch.object(manage, "ROOT", self.root)
        root.start()
        self.addCleanup(root.stop)
        docker = patch.object(manage.subprocess, "run")
        self.run_docker = docker.start()
        self.addCleanup(docker.stop)

    def test_path_must_be_explicit(self):
        self.env.unlink()
        with self.assertRaisesRegex(ValueError, "DEPLOY_PATH"):
            manage.main("build")
        for path in ("", "  ", "relative", "/"):
            self.env.write_text(f"DEPLOY_PATH={path}\n")
            with self.assertRaisesRegex(ValueError, "DEPLOY_PATH"):
                manage.main("run")
        self.run_docker.assert_not_called()

    def test_local_build_and_update_preserve_data(self):
        manage.main("build")
        args = self.run_docker.call_args.args[0]
        self.assertIn("--load", args)
        self.assertNotIn("--push", args)
        self.assertEqual(args[args.index("-t") + 1], "urocissa:4.1.0-beta.2")
        compose = self.directory / "compose.yaml"
        self.assertIn("image: urocissa:4.1.0-beta.2", compose.read_text())
        self.assertIn("0.0.0.0:15673:5673", compose.read_text())
        media = self.directory / "data/photo.jpg"
        media.write_bytes(b"original")
        self.version.write_text('{"version":"4.1.0"}')
        manage.main("run")
        self.assertIn("image: urocissa:4.1.0\n", compose.read_text())
        self.assertIn("never", self.run_docker.call_args.args[0])
        manage.main("clean")
        self.assertEqual(self.run_docker.call_args.args[0][-1], "down")
        self.assertEqual(media.read_bytes(), b"original")

    def test_host_binding(self):
        for ip in ("127.0.0.1", "0.0.0.0", "192.168.0.32"):
            self.env.write_text(f'DEPLOY_PATH="{self.directory}"\nHOST_IP={ip}\n')
            manage.main("config")
            self.assertIn(f'"{ip}:8080:5673"', (self.directory / "compose.yaml").read_text())

    def test_http_must_be_explicit(self):
        compose = self.directory / "compose.yaml"
        manage.main("config")
        self.assertIn('UROCISSA_ALLOW_HTTP: "false"', compose.read_text())
        self.env.write_text(self.env.read_text() + "ALLOW_HTTP=true\n")
        manage.main("config")
        self.assertIn('UROCISSA_ALLOW_HTTP: "true"', compose.read_text())
        self.env.write_text(self.env.read_text() + "ALLOW_HTTP=invalid\n")
        with self.assertRaisesRegex(ValueError, "ALLOW_HTTP"):
            manage.main("run")
        self.run_docker.assert_not_called()

    @patch.dict(manage.os.environ, {"ADMIN_USER": "alex"})
    def test_account_commands_use_local_image_and_deployment(self):
        for action in ("init", "recover"):
            manage.main(action)
            call = self.run_docker.call_args
            self.assertEqual(call.kwargs["cwd"], self.directory)
            self.assertEqual(call.args[0][-6:], ["--pull", "never", "urocissa", "admin", action, "alex"])

    def test_invalid_binding_does_not_deploy(self):
        for setting in ("HOST_IP=invalid", "HOST_IP=", "HOST_PORT=65536", "HOST_PORT=0"):
            self.env.write_text(f'DEPLOY_PATH="{self.directory}"\n{setting}\n')
            with self.assertRaisesRegex(ValueError, setting.split("=")[0]):
                manage.main("run")
        self.run_docker.assert_not_called()

    def test_unrelated_compose_is_untouched(self):
        self.directory.mkdir()
        compose = self.directory / "compose.yaml"
        compose.write_text("services: {}")
        with self.assertRaisesRegex(ValueError, "unrelated"):
            manage.main("run")
        self.assertEqual(compose.read_text(), "services: {}")
        self.run_docker.assert_not_called()

    def test_invalid_version_does_not_build(self):
        self.version.write_text('{"version":"bad/tag"}')
        with self.assertRaisesRegex(ValueError, "version"):
            manage.main("build")
        self.run_docker.assert_not_called()
