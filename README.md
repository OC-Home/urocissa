![螢幕擷取畫面 2024-10-17 213036](https://github.com/user-attachments/assets/b8de7937-1916-4b73-9c31-667c7eb1a23d)

# Urocissa

Urocissa is a self-hosted gallery designed to serve massive collections, capable of handling millions of images and videos. It is built using Rust and Vue.

## Table of Contents

- [Motivation](#motivation)
- [Demo](#demo)
- [Advantages](#advantages)
- [Limitations](#limitations)
- [Quick Setup](#quick-setup)
- [Build from Source](#build-from-source-without-using-docker)

## Motivation

The goal of this project is to efficiently serve one million photos on a 4 GB RAM server, providing smooth scrubbable scrolling, infinite photo streams, and instant search and selection, without waiting for the entire database to load in the browser.

## Demo

You can explore the features of Urocissa through the following demos:

### Standard Demo

[https://demo.photoserver.tw](https://demo.photoserver.tw)

This demo showcases the typical usage of Urocissa, allowing you to experience its core features and user interface.

### One-Million-Photo Demo

[https://demo-million.photoserver.tw](https://demo-million.photoserver.tw)

This demo demonstrates Urocissa's ability to manage 1,000,000 photos, showcasing the power and scalability of Urocissa. Since I don't have access to a million unique images, the photos in this demo are replaced with placeholders.

Both demos are currently in read-only mode, and uploading files or editing tags is not permitted at this time.

## Advantages

- **Blazing Fast Performance**: Index photos with a pure Rust crate. Instantly serve, search, and filter one million photos in under a second using an in-memory cached database.

- **Memory Efficient**: Even with the entire database cached in memory, both the standard demo and the one-million-photo demo can run seamlessly on a single server with just 4 GB of RAM.

- **Infinite Photo Stream**: Experience endless scrolling without pagination. No lazy loading needed. Urocissa uses advanced virtual scrolling to serve one million photos, overcoming the DOM height limit of 33,554,400px (see [TanStack/virtual#616](https://github.com/TanStack/virtual/issues/616)).

- **Instant Data Search**: Use boolean operators such as 'and', 'or', or 'not' to search your data instantly. Find examples of search queries [here](docs/SEARCH.md).

## Limitations

| Feature                    | Status |
| -------------------------- | ------ |
| Upload Videos and Photos   | ✅     |
| Auto Backup Folders        | ✅     |
| Download Photos and Videos | ✅     |
| EXIF Data                  | ✅     |
| User-Defined Tags          | ✅     |
| Duplicate Handling         | ✅     |
| Instant Select All         | ✅     |
| Find in Timeline           | ✅     |
| Responsive Layout          | ✅     |
| Docker Installation        | ✅     |
| Shareable Albums           | ✅     |
| Rotation Images            | ✅     |
| Discovery                  | ⏳     |
| Multi-User Support         | ❌     |
| Object/Face Recognition    | ❌     |
| Geolocation/Map            | ❌     |
| Android App                | ❌     |
| External Libraries         | ❌     |
| Existing Folders           | ❌     |

## Memory Usage Estimate

Urocissa uses an in-memory cached database to ensure instant access and blazing-fast search. Based on a local V6 performance benchmark, the following table estimates the RAM needed to handle large numbers of photos:

| Photo Count | Estimated RAM Usage |
| ----------- | ------------------- |
| 1 million   | ~0.49 GiB           |
| 2 million   | ~0.98 GiB           |
| 3 million   | ~1.47 GiB           |
| 4 million   | ~1.96 GiB           |
| 5 million   | ~2.45 GiB           |
| 6 million   | ~2.95 GiB           |
| 8 million   | ~3.93 GiB           |
| 10 million  | ~4.91 GiB           |

The 1-million-record run reached a peak RSS (resident memory) of 502.6 MiB, including a full-selection edit and write-behind drain. The benchmark uses metadata-only records, so media files are not included. Larger values are linear extrapolations; actual usage may vary with allocator behavior, indexing options, and memory reuse patterns.

## Quick Setup

- **Windows Users**: You can download the installation file directly from the [Releases](https://github.com/hsa00000/urocissa/releases) page.

### Build and run a local Docker image

On Linux, install GNU Make, Python 3.9+, Docker Engine, Buildx and Docker Compose v2.
From the repository root, copy `.env.example` to `.env` if you have no local configuration.
Set `DEPLOY_PATH` to an absolute directory on the Docker host that your user can write to.
Quote paths with spaces. Each Docker target requires this setting in the file.
There is no default deployment directory.

```dotenv
DEPLOY_PATH=/srv/urocissa
HOST_PORT=8080
HOST_IP=0.0.0.0
```

The default mapping publishes container port 5673 on port 8080 of all host IPv4
interfaces. Use `HOST_IP=127.0.0.1` for local access only, or specify the host's LAN
IPv4 address to bind to that interface. Set `HOST_PORT` to change the published port.
Use HTTPS with a reverse proxy that preserves the original Host (including any
non-default port) and Origin. Restrict direct access to the backend. HTTP login
is enabled for loopback. Only on a trusted isolated LAN, set `ALLOW_HTTP=true`
in `.env` to allow unencrypted login from other machines.

```bash
make docker-build
# Only for an installation with no administrator and no legacy password
make docker-admin-init ADMIN_USER=admin
make docker-run
```

The build downloads base images and dependencies, then loads `urocissa:<version>`
into the local Docker engine. The tag comes from [version.json](version.json).
The Make targets never push the image. Compose only uses the local image.
For upgrades, stop the service and back up the entire data directory including
hidden files. Repeat `make docker-build` and `make docker-run`. An existing global
password migrates to the account `admin` on startup. A deployment with no password
stays locked until you initialize the first account. All gallery access, including
old share links, requires an administrator session. See the
[account guide](docs/account-management/README.md) for recovery and migration. Use `make docker-run`
to apply port or Compose changes. A restart alone keeps the existing container.

| Command | Effect |
| --- | --- |
| `make docker-config` | Prepare the deployment directory without building or starting anything |
| `make docker-build` | Build and load the image, then generate the deployment files |
| `make docker-run` | Refresh the configuration and start or update the service in the background |
| `make docker-admin-init ADMIN_USER=admin` | Create the first administrator interactively while stopped |
| `make docker-admin-recover ADMIN_USER=admin` | Reset a local account password and revoke its sessions while stopped |
| `make docker-stop` | Stop the container |
| `make docker-restart` | Restart the existing container |
| `make docker-logs` | Follow the last 100 log lines and new messages |
| `make docker-clean` | Remove the container and network while keeping the image, configuration and data |

The generated `compose.yaml` lives in `DEPLOY_PATH`. Place customizations such as
read-only media mounts in `compose.override.yaml` alongside it. Compose runs the app
as the generating user's UID and GID and mounts `./data` at `/data` for
`config.json`, `db/`, `object/` and `upload/`. Back up that directory.
The first run starts an empty gallery unless you supply existing data.
Changing `DEPLOY_PATH` creates a separate deployment and never migrates the native
gallery. Stop or clean the previous deployment before switching paths.

The legacy `run_urocissa_docker.sh` launcher uses the published Docker Hub image
and separate storage under `gallery-backend/`. Use the Make targets above for a
locally built image.

## Build from Source (Without Using Docker)

### Local development with Make

Install GNU Make, a recent Node.js 22.x release with npm, and the current stable Rust toolchain with Cargo. On Debian or Ubuntu, install the native build tools, OpenSSL headers, and FFmpeg (including `ffprobe`) with `sudo apt install make build-essential pkg-config libssl-dev ffmpeg`.

From the repository root, run `make` for the target list, then `make init` to install the gallery frontend dependencies and fetch the locked Rust dependencies. On a fresh installation, run `make admin-init ADMIN_USER=admin` and enter a password twice (at least 12 characters). With the server stopped, use `make admin-recover ADMIN_USER=admin` to recover an existing account. Run `make run` to build the frontend and start the app at [http://127.0.0.1:5673](http://127.0.0.1:5673) with the default configuration. The backend creates `config.json` and initializes its local redb database on first launch. It uses the OS application data directory by default, or `gallery-backend` if there is already a `db` or `object` directory there.

For development with hot reload, start `make dev-backend` in one terminal and `make dev-frontend` in another once the backend is ready. Open [http://localhost:5173](http://localhost:5173). Vite forwards API requests to `127.0.0.1:5673`, so keep the backend on port `5673` for this workflow.

Run `make build` to build both parts, `make test` to run frontend and Rust tests, `make check` for type and compile checks, and `make lint` for frontend linting. The Makefile targets cover the gallery app. The separate Nuxt site has its own [setup instructions](gallery-site/README.md).

For manual setup, see the [Linux guide](docs/LINUX.md) or the [Windows guide](docs/WINDOWS.md).
