"""Manage a local Urocissa deployment from the repository root."""

import hashlib
from ipaddress import IPv4Address
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
COMMANDS = {
    "run": ["up", "-d", "--pull", "never", "--no-build"],
    "stop": ["stop"],
    "restart": ["restart"],
    "logs": ["logs", "--tail", "100", "--follow"],
    "clean": ["down"],
}


def deployment() -> tuple[Path, IPv4Address, int]:
    env = ROOT / ".env"
    if not env.is_file():
        raise ValueError("missing .env. Copy .env.example to .env and set DEPLOY_PATH.")
    # Read only these values. Never execute the file or inherit a shell path.
    settings = {}
    for line in env.read_text().splitlines():
        key, _, value = line.partition("=")
        key = key.strip()
        if key in ("DEPLOY_PATH", "HOST_IP", "HOST_PORT"):
            fields = shlex.split(value, comments=True)
            if len(fields) > 1:
                raise ValueError(f"quote {key} in .env if it contains spaces")
            settings[key] = fields[0].strip() if fields else ""

    path = Path(settings.get("DEPLOY_PATH", ""))
    if not path.is_absolute() or path.resolve() == Path("/"):
        raise ValueError("set DEPLOY_PATH in .env to an absolute directory other than /")
    try:
        host_ip = IPv4Address(settings.get("HOST_IP", "0.0.0.0"))
    except ValueError as exc:
        raise ValueError("HOST_IP in .env must be an IPv4 address") from exc
    port = settings.get("HOST_PORT", "8080")
    if not re.fullmatch(r"[0-9]{1,5}", port) or not 1 <= int(port) <= 65535:
        raise ValueError("HOST_PORT in .env must be between 1 and 65535")
    return path.resolve(), host_ip, int(port)


def image_name() -> str:
    metadata = json.loads((ROOT / "version.json").read_text())
    version = metadata.get("version") if isinstance(metadata, dict) else None
    if not isinstance(version, str) or not re.fullmatch(
        r"[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}", version
    ):
        raise ValueError("version.json must contain a valid Docker tag in 'version'")
    return f"urocissa:{version}"


def write_compose(compose: Path, template: str, image: str, host_ip: IPv4Address, port: int) -> None:
    directory = compose.parent
    data = directory / "data"
    data.mkdir(parents=True, exist_ok=True)
    # Distinct paths may have the same basename. Keep their Compose projects separate.
    content = template.format(
        image=image, host_ip=host_ip, port=port, uid=os.getuid(), gid=os.getgid(),
        project=hashlib.sha256(os.fsencode(directory)).hexdigest()[:12],
    )
    with tempfile.NamedTemporaryFile(mode="w", dir=directory, delete=False) as temp:
        temp.write(content)
    os.replace(temp.name, compose)
    print(f"{image} | {compose} | {data} -> /data", flush=True)


def main(action: str) -> None:
    directory, host_ip, port = deployment()
    compose = directory / "compose.yaml"
    template = (ROOT / "docker/compose.yaml.in").read_text()
    marker = template.splitlines()[0]
    if compose.is_symlink() or (compose.exists() and not compose.read_text().startswith(marker)):
        raise ValueError(f"refusing to replace or manage an unrelated {compose}")

    if action in ("build", "config", "run"):
        image = image_name()
        if action == "build":
            subprocess.run(
                ["docker", "buildx", "build", "--load", "-t", image, "-f", "docker/Dockerfile", "."],
                cwd=ROOT, check=True,
            )
        write_compose(compose, template, image, host_ip, port)
    elif not compose.is_file():
        raise ValueError(f"{compose} not found. Run make docker-run first.")

    if action in COMMANDS:
        args = ["docker", "compose", "-f", "compose.yaml"]
        if (directory / "compose.override.yaml").is_file():
            args.extend(["-f", "compose.override.yaml"])
        subprocess.run([*args, *COMMANDS[action]], cwd=directory, check=True)


if __name__ == "__main__":
    try:
        main(sys.argv[1])
    except (ValueError, OSError) as exc:
        sys.exit(f"Urocissa: {exc}")
    except subprocess.CalledProcessError as exc:
        sys.exit(exc.returncode)
