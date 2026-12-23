"""Run with python3 -B -m unittest discover -s docker."""

import json
from pathlib import Path
import shutil
import subprocess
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
        for name in ("compose.yaml", "nginx.conf"):
            shutil.copy(manage.ROOT / "docker" / name, self.root / "docker")
        self.certs = self.directory / "certs"
        self.certs.mkdir(parents=True)
        (self.certs / "fullchain.pem").write_bytes(b"private certificate")
        (self.certs / "privkey.pem").write_bytes(b"private key")
        root = patch.object(manage, "ROOT", self.root)
        root.start()
        self.addCleanup(root.stop)
        trust = patch.object(manage, "prepare_trust_download")
        trust.start()
        self.addCleanup(trust.stop)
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
        settings = self.directory / ".env"
        self.assertIn("UROCISSA_IMAGE=urocissa:4.1.0-beta.2", settings.read_text())
        self.assertIn("UROCISSA_HOST_PORT=15673", settings.read_text())
        self.assertIn("UROCISSA_HOST_IP=0.0.0.0", settings.read_text())
        self.assertIn("pull_policy: never", compose.read_text())
        media = self.directory / "data/photo.jpg"
        media.write_bytes(b"original")
        self.version.write_text('{"version":"4.1.0"}')
        manage.main("run")
        self.assertIn("UROCISSA_IMAGE=urocissa:4.1.0\n", settings.read_text())
        self.assertIn("--no-build", self.run_docker.call_args.args[0])
        manage.main("clean")
        self.assertEqual(self.run_docker.call_args.args[0][-1], "down")
        self.assertEqual(media.read_bytes(), b"original")

    def test_concurrency_limits_and_override_survive_refresh(self):
        override = self.directory / "compose.override.yaml"
        custom = "services: {urocissa: {volumes: ['/mnt/example:/media']}}"
        override.write_text(custom)
        manage.main("config")
        settings = self.directory / ".env"
        self.assertIn("UROCISSA_MEDIA_CONCURRENCY=8", settings.read_text())
        self.env.write_text(self.env.read_text() + "MEDIA_CONCURRENCY=4\n")
        manage.main("run")
        self.assertIn("UROCISSA_MEDIA_CONCURRENCY=4", settings.read_text())
        self.assertIn("compose.override.yaml", self.run_docker.call_args.args[0])
        self.assertEqual(override.read_text(), custom)
        for invalid in ("0", "33", "abc"):
            self.env.write_text(self.env.read_text() + f"MEDIA_CONCURRENCY={invalid}\n")
            with self.assertRaisesRegex(ValueError, "MEDIA_CONCURRENCY"):
                manage.main("config")

    def test_host_binding(self):
        for ip in ("127.0.0.1", "0.0.0.0", "192.168.0.32"):
            self.env.write_text(f'DEPLOY_PATH="{self.directory}"\nHOST_IP={ip}\n')
            manage.main("config")
            settings = (self.directory / ".env").read_text()
            self.assertIn(f"UROCISSA_HOST_IP={ip}", settings)
            self.assertIn("UROCISSA_HOST_PORT=8080", settings)

    def test_verbatim_configuration_preserves_user_certificate_and_key(self):
        for _ in range(2):
            manage.main("config")
        for name in ("compose.yaml", "nginx.conf"):
            self.assertEqual((self.root / "docker" / name).read_bytes(), (self.directory / name).read_bytes())
        self.assertEqual((self.certs / "fullchain.pem").read_bytes(), b"private certificate")
        self.assertEqual((self.certs / "privkey.pem").read_bytes(), b"private key")
        self.run_docker.assert_not_called()

    def test_incomplete_pair_stops_without_overwriting(self):
        (self.certs / "privkey.pem").unlink()
        with self.assertRaisesRegex(ValueError, "Incomplete certificate"):
            manage.main("run")
        self.assertEqual((self.certs / "fullchain.pem").read_bytes(), b"private certificate")
        self.run_docker.assert_not_called()

    def test_unrelated_files_are_untouched(self):
        for name in (".env", "nginx.conf"):
            path = self.directory / name
            path.write_text("user file")
            with self.assertRaisesRegex(ValueError, "unrelated"):
                manage.main("config")
            self.assertEqual(path.read_text(), "user file")
            path.unlink()
        self.run_docker.assert_not_called()

    def test_can_upgrade_previous_generated_compose(self):
        compose = self.directory / "compose.yaml"
        compose.write_bytes(manage.LEGACY + b" Use compose.override.yaml for custom settings.")
        manage.main("config")
        self.assertEqual(compose.read_bytes(), (self.root / "docker/compose.yaml").read_bytes())

    def test_first_admin_uses_stdin_once_without_serializing_credentials(self):
        settings = "ADMIN_USER=alex\nADMIN_PASSWORD='long $password # with spaces'"
        self.env.write_text(self.env.read_text() + "OTHER_SECRET=private\n" + settings + "\n")
        manage.main("run")
        bootstrap, start = self.run_docker.call_args_list
        self.assertIn("-T", bootstrap.args[0])
        self.assertEqual(bootstrap.args[0][-3:], ["urocissa", "admin", "init-from-env"])
        self.assertEqual(bootstrap.kwargs["input"], settings.encode())
        self.assertEqual(bootstrap.kwargs["cwd"], self.directory)
        self.assertIn("up", start.args[0])
        self.assertNotIn("input", start.kwargs)
        for text in (str(bootstrap.args), str(start), (self.directory / "compose.yaml").read_text(), (self.directory / ".env").read_text()):
            self.assertNotIn("$password", text)
            self.assertNotIn("alex", text)

        (self.directory / "data" / ".accounts-initialized").write_text("1")
        self.run_docker.reset_mock()
        manage.main("run")
        self.run_docker.assert_called_once()
        self.assertEqual(self.run_docker.call_args, start)

    def test_empty_settings_preserve_interactive_setup(self):
        self.env.write_text(self.env.read_text() + "ADMIN_USER=\nADMIN_PASSWORD=\n")
        manage.main("run")
        self.run_docker.assert_called_once()
        self.assertIn("up", self.run_docker.call_args.args[0])

    def test_setup_after_locked_start_releases_database_before_init(self):
        db = self.directory / "data" / "db"
        db.mkdir(parents=True)
        (db / "auth.redb").touch()
        self.env.write_text(self.env.read_text() + "ADMIN_USER=alex\nADMIN_PASSWORD='valid test password'\n")
        manage.main("run")
        stop, bootstrap, start = self.run_docker.call_args_list
        self.assertEqual(stop.args[0][-2:], ["stop", "urocissa"])
        self.assertIn("init-from-env", bootstrap.args[0])
        self.assertIn("up", start.args[0])

    def test_failed_bootstrap_prevents_start(self):
        self.env.write_text(self.env.read_text() + "ADMIN_USER=alex\n")
        self.run_docker.side_effect = manage.subprocess.CalledProcessError(1, ["docker"])
        with self.assertRaises(manage.subprocess.CalledProcessError):
            manage.main("run")
        self.run_docker.assert_called_once()
        self.assertIn("init-from-env", self.run_docker.call_args.args[0])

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


class CertificateTest(unittest.TestCase):
    def test_generation_and_reuse_with_lan_address(self):
        with tempfile.TemporaryDirectory() as folder:
            directory = Path(folder)
            ip = manage.IPv4Address("0.0.0.0")
            with patch.object(manage.shutil, "which", return_value="/usr/bin/hostname"), \
                    patch.object(manage.subprocess, "check_output", return_value="192.168.0.32 "):
                cert = manage.ensure_certificate(directory, ip)
            key = cert.parent / "privkey.pem"
            self.assertEqual(key.stat().st_mode & 0o777, 0o600)
            info = subprocess.check_output(
                ["openssl", "x509", "-in", str(cert), "-noout", "-ext", "subjectAltName"],
                text=True, timeout=5,
            )
            for name in ("DNS:localhost", "IP Address:127.0.0.1", "IP Address:192.168.0.32"):
                self.assertIn(name, info)
            original = cert.read_bytes(), key.read_bytes()
            manage.ensure_certificate(directory, ip)
            self.assertEqual(original, (cert.read_bytes(), key.read_bytes()))

    def test_download_contains_only_the_verified_trust_certificate(self):
        with tempfile.TemporaryDirectory() as folder:
            directory = Path(folder)
            chain = manage.ensure_certificate(directory, manage.IPv4Address("127.0.0.1"))
            original = chain.read_bytes()
            with chain.open("ab") as output:
                output.write(chain.with_name("privkey.pem").read_bytes())
            manage.prepare_trust_download(directory, chain)
            download = directory / "public-certificates" / "urocissa-trust.crt"
            self.assertEqual(download.read_bytes(), original)
            self.assertEqual(download.stat().st_mode & 0o777, 0o644)

            ca = chain.with_name("trust-ca.pem")
            ca_key = directory / "ca-key.pem"
            subprocess.run([
                "openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                "-subj", "/CN=Test CA", "-addext", "basicConstraints=critical,CA:TRUE",
                "-keyout", str(ca_key), "-out", str(ca),
            ], check=True, timeout=10, capture_output=True)
            with self.assertRaisesRegex(ValueError, "does not verify"):
                manage.prepare_trust_download(directory, chain)

            signing_request = directory / "server.csr"
            subprocess.run([
                "openssl", "req", "-new", "-subj", "/CN=localhost", "-key",
                str(chain.with_name("privkey.pem")), "-out", str(signing_request),
            ], check=True, timeout=10, capture_output=True)
            subprocess.run([
                "openssl", "x509", "-req", "-in", str(signing_request), "-CA", str(ca),
                "-CAkey", str(ca_key), "-set_serial", "1", "-days", "1", "-out", str(chain),
            ], check=True, timeout=10, capture_output=True)
            manage.prepare_trust_download(directory, chain)
            self.assertEqual(download.read_bytes(), ca.read_bytes())
            ca.unlink()
            manage.prepare_trust_download(directory, chain)
            self.assertFalse(download.exists())
