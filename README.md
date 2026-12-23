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

On Linux, install GNU Make, Python 3.9+, OpenSSL, Docker Engine, Buildx and Docker Compose v2.
From the repository root, copy `.env.example` to `.env` if you have no local configuration.
Set `DEPLOY_PATH` to an absolute directory on the Docker host that your user can write to.
Quote paths with spaces. Each Docker target requires this setting in the file.
There is no default deployment directory.

```dotenv
DEPLOY_PATH=/srv/urocissa
HOST_PORT=8080
HOST_IP=0.0.0.0
MEDIA_CONCURRENCY=8
ADMIN_USER=
ADMIN_PASSWORD=
```

For automatic first-time setup, set both `ADMIN_USER` and `ADMIN_PASSWORD` in the
repository's `.env` before `make docker-run`. Use a unique password of at least
12 characters (maximum 256 bytes). Quote it with single quotes to preserve spaces
and special characters. Restrict the file to your user with `chmod 600 .env`.
The Make launcher sends only these settings to a one-time container over stdin.
The password never goes into the generated Compose file. Clear both fields after
the first successful login. Subsequent starts preserve all accounts and passwords.
If the locked server is already running without an account, `make docker-run`
stops the backend to release the database lock before creating the account.

By default, Nginx serves HTTPS on port 8080 on all host IPv4 interfaces.
Open `https://<host-LAN-IP>:8080/` from the LAN, or
[https://localhost:8080/](https://localhost:8080/) on the server.
Set `HOST_IP=127.0.0.1` for local access only, or specify the host's LAN IPv4
address to bind only to that interface. Set `HOST_PORT` to change the HTTPS port.
The application's port 5673 is only exposed inside Compose.

```bash
make docker-config
make docker-build
make docker-run
```

`make docker-config` (also `make docker config`) copies [compose.yaml](docker/compose.yaml)
and [nginx.conf](docker/nginx.conf) verbatim into `DEPLOY_PATH`. It writes a separate
deployment `.env` for Compose with only non-secret values. Build and run also prepare
these files. To provide your own certificate, place both `certs/fullchain.pem` and
`certs/privkey.pem` in that directory first. Keep the private key unencrypted for
unattended startup and readable only by its owner. A partial pair stops setup to
protect the remaining file.

If neither file exists, OpenSSL creates a local self-signed pair without external
validation. It includes localhost, loopback and the selected IPv4 address or detected
host IPs. Existing files are reused. Browsers may warn until the certificate is
trusted. Verify its fingerprint on the host before trusting it on clients. After
an IP change, replace the pair or move both files to a secure backup and run
`make docker-run` to generate a fresh one. Never distribute the private key.

The HTTPS certificate page at `/certificates` offers the public self-signed
certificate to download as `urocissa-trust.crt`. For a private CA, put its public
root certificate at `certs/trust-ca.pem` and run `make docker-run`. Deployment
checks that the CA verifies the configured server chain before offering it. With
a publicly trusted certificate, leave `certs/trust-ca.pem` absent. To confirm a
download before trusting it, compare its SHA-256 certificate fingerprint with
the output of `openssl x509 -in public-certificates/urocissa-trust.crt -noout -fingerprint -sha256`
from the deployment directory over a trusted channel.

For interactive setup, leave both fields empty and run
`make docker-admin-init ADMIN_USER=admin` between the two commands. Without
either setup method or a legacy password, the gallery stays locked.

The build downloads base images and dependencies, then loads `urocissa:<version>`
into the local Docker engine. The tag comes from [version.json](version.json).
The Make targets never push the image. Compose uses the local Urocissa image and pulls the official Nginx image if missing.
For upgrades, stop the service and back up the entire data directory including
hidden files. Repeat `make docker-build` and `make docker-run`. An existing global
password migrates to the account `admin` on startup. A deployment with no password
stays locked until you initialize the first account. All gallery access, including
old share links, requires an administrator session. See the
[account guide](docs/account-management/README.md) for recovery and migration. Use `make docker-run`
to apply port or Compose changes. A restart alone keeps the existing container.

| Command | Effect |
| --- | --- |
| `make docker-config` | Copy Compose and Nginx configuration and prepare storage and HTTPS certificates |
| `make docker-build` | Build and load the image, then generate the deployment files |
| `make docker-run` | Refresh the configuration and start or update the service in the background |
| `make docker-admin-init ADMIN_USER=admin` | Create the first administrator interactively while stopped |
| `make docker-admin-recover ADMIN_USER=admin` | Reset a local account password and revoke its sessions while stopped |
| `make docker-stop` | Stop both services |
| `make docker-restart` | Restart the existing services |
| `make docker-logs` | Follow the last 100 log lines and new messages |
| `make docker-clean` | Remove both containers and the network while keeping images, configuration, certificates and data |

Edit the tracked files in `docker/` for shared changes. Place local customizations such as
read-only media mounts in `compose.override.yaml` alongside it. Compose runs the app
as the generating user's UID and GID and mounts `./data` at `/data` for
`config.json`, `db/`, `object/` and `upload/`. Back up that directory.
The first run starts an empty gallery unless you supply existing data.
Changing `DEPLOY_PATH` creates a separate deployment and never migrates the native
gallery. Stop or clean the previous deployment before switching paths.

### Server folder imports

Mount any external source in `DEPLOY_PATH/compose.override.yaml` to keep the
mapping across upgrades. For example, the following publishes a read-only
photo directory to the backend at `/media`.

```yaml
services:
  urocissa:
    volumes:
      - type: bind
        source: /mnt/photos
        target: /media
        read_only: true
        bind:
          create_host_path: false
```

After `make docker-run`, select the container path in the import dialog.
The gallery counts the media first, reads a bounded number of files concurrently,
then copies and indexes new originals in depth-first filename order. Duplicate
content is counted separately. Reserve enough free space for originals and previews.
Stopping discards queued work and interrupts hashing. A file that has started
publication, including video processing, can take time to finish safely.

Set `MEDIA_CONCURRENCY` in the repository's `.env` to 1–32 (default 8) and rerun
`make docker-run`. For native launches, use `UROCISSA_MEDIA_CONCURRENCY` in the
process environment. Imports, watched paths, upload indexing and reindexing
share the media concurrency limit. Docker also sets the backend open file limit to 65536.

The latest terminal report, including failed paths, lives in
`data/db/folder-import-last.json` under the Docker deployment. Correct unreadable
or damaged files and retry just those files from the dialog. Finishing a new job
replaces that report. A canceled job does not delete files already imported.
To continue a canceled directory scan, select the same folder again.

### Media deletion history

Permanent deletion records the original media's BLAKE3 ID in the gallery database. New uploads, folder imports, and watched folders skip active deletion records and items in the trash. Removing an album or moving media out of an album keeps the media eligible for sync.

Open **Account → 素材删除记录** to allow a previously deleted file to sync again or to check for deleted content that is currently visible in the gallery. An administrator can import historical IDs from a trusted record using the authenticated and CSRF-protected `POST /api/admin/media-deletions/import` endpoint. It accepts up to 256 lowercase, full-length hashes and the historical deletion timestamp in milliseconds as `{ "hashes": [...], "deletedAt": 1234567890000 }`. Existing history entries retain their current settings.

The legacy `run_urocissa_docker.sh` launcher uses the published Docker Hub image
and separate storage under `gallery-backend/`. Use the Make targets above for a
locally built image.

## Android APK releases

Visitors can open **Android 下载** on the login page or go directly to `/android`.
The sidebar also links to **Android 下载** and **Android 版本管理**. Administrators
can upload drafts and enable **公开下载** in version management.

On the machine running the backend, a build script can upload a draft directly to the IPv4 loopback listener without a login. For Docker, run the request inside the backend container. Use the APK's build version name and version code.

```sh
curl --fail-with-body \
  -H 'Content-Type: application/vnd.android.package-archive' \
  --data-binary '@app-release.apk' \
  'http://127.0.0.1:5674/api/android/releases?code=42&name=1.4.0'
```

The local listener only accepts APK uploads. Publish drafts through the administrator page. Set `UROCISSA_LOCAL_APK_UPLOAD_PORT` on the backend to change the local port, or set it to `0` to disable this listener.

## Build from Source (Without Using Docker)

### Local development with Make

Install GNU Make, a recent Node.js 22.x release with npm, and the current stable Rust toolchain with Cargo. On Debian or Ubuntu, install the native build tools, OpenSSL headers, and FFmpeg (including `ffprobe`) with `sudo apt install make build-essential pkg-config libssl-dev ffmpeg`.

From the repository root, run `make` for the target list, then `make init` to install the gallery frontend dependencies and fetch the locked Rust dependencies. On a fresh installation, either set the two administrator fields in the repository’s `.env` before `make run` or `make dev-backend`, or run `make admin-init ADMIN_USER=admin` and enter a password twice (at least 12 characters). Native launches do not need `DEPLOY_PATH`. With the server stopped, use `make admin-recover ADMIN_USER=admin` to recover an existing account. Run `make run` to build the frontend and start the app at [http://127.0.0.1:5673](http://127.0.0.1:5673) with the default configuration. The backend creates `config.json` and initializes its local redb database on first launch. It uses the OS application data directory by default, or `gallery-backend` if there is already a `db` or `object` directory there.

For development with hot reload, start `make dev-backend` in one terminal and `make dev-frontend` in another once the backend is ready. Open [http://localhost:5173](http://localhost:5173). Vite forwards API requests to `127.0.0.1:5673`, so keep the backend on port `5673` for this workflow.

Run `make build` to build both parts, `make test` to run frontend and Rust tests, `make check` for type and compile checks, and `make lint` for frontend linting. The Makefile targets cover the gallery app. The separate Nuxt site has its own [setup instructions](gallery-site/README.md).

For manual setup, see the [Linux guide](docs/LINUX.md) or the [Windows guide](docs/WINDOWS.md).
