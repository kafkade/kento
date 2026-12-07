# Self-hosting kento with Docker

This guide takes you from zero to a running, TLS-protected kento web server
(`kento-server`) in a container with persistent storage. It covers the quick
start, configuration, reverse proxy setup, backups, upgrades, troubleshooting,
and security.

If you have basic Docker experience, the [quick start](#quick-start) should get
you online in a few minutes; the reverse proxy section adds automatic HTTPS.

See [ADR-018: Docker Deployment](adr/018-docker-deployment.md) for the design
rationale behind this packaging.

> **Read this first — authentication.** The kento web UI does **not** have a
> built-in login. Anyone who can reach the server can read and modify your
> library. Only the `/admin` diagnostics page can be password-protected (see
> [Admin diagnostics auth](#admin-diagnostics-auth)). **Do not expose kento
> directly to the internet.** Run it on a trusted local network, or put it behind
> a reverse proxy that enforces TLS *and* authentication — see
> [Reverse proxy (TLS)](#reverse-proxy-tls) and
> [Security considerations](#security-considerations).

## Prerequisites

- **Docker Engine** 20.10 or newer.
- **Docker Compose** v2 (the `docker compose` subcommand; bundled with recent
  Docker Desktop and the `docker-compose-plugin` package on Linux).
- A **local filesystem** for the data volume. SQLite runs in WAL mode, which
  requires real file locking; network filesystems (NFS, SMB/CIFS) are not
  supported.

Check your versions:

```sh
docker --version
docker compose version
```

## Quick start

The repository ships a `Dockerfile` and a `docker-compose.yml`. From the repo
root:

```sh
docker compose up -d --build
```

This builds the image, creates a named `kento-data` volume, and starts the
server. It is reachable at <http://localhost:3000>.

Confirm it is healthy:

```sh
curl http://localhost:3000/health
# {"status":"ok","version":"..."}
```

Follow the logs (database migrations run automatically on first start):

```sh
docker compose logs -f kento
```

Stop it — your data is preserved in the `kento-data` volume:

```sh
docker compose down
```

That's the whole loop: `up` to start, `logs` to watch, `down` to stop. Data
survives `down`/`up` because it lives in a named volume, not the container.

### Running without Compose

If you prefer plain `docker`:

```sh
docker build -t kento:latest .

docker run -d --name kento \
  -p 3000:3000 \
  -v kento-data:/data \
  kento:latest
```

### Using a published image

If a prebuilt image is available for your platform, skip the build and reference
it directly instead of `build: .`:

```yaml
services:
  kento:
    image: ghcr.io/kafkade/kento-web:latest
    # ...
```

Pin a specific version tag rather than `latest` for reproducible deployments.

## Configuration reference

The server is configured entirely through environment variables (each has an
equivalent CLI flag for non-Docker use). The image ships with container-friendly
defaults: it binds `0.0.0.0:3000` and stores data in `/data`.

| Variable | Flag | Default (native) | Default (image) | Description |
|---|---|---|---|---|
| `KENTO_HOST` | `--host` | `127.0.0.1` | `0.0.0.0` | Address to bind. The image binds all interfaces so the port is reachable from outside the container. |
| `KENTO_PORT` | `--port` | `3000` | `3000` | Port to listen on. |
| `KENTO_DATA_DIR` | — | current dir | `/data` | Directory for the database (and default location for exports). |
| `KENTO_DB` | `--db-path` | `$KENTO_DATA_DIR/kento.db` | `/data/kento.db` | Explicit database file path. Overrides `KENTO_DATA_DIR` for the DB location. |
| `KENTO_STATIC_DIR` | `--static-dir` | embedded assets | embedded assets | Serve static assets from a directory instead of the assets baked into the binary. Rarely needed. |
| `RUST_LOG` | — | `info` | `info` | Log filter. Accepts `error`, `warn`, `info`, `debug`, `trace`, or per-target filters (e.g. `kento_server=debug,info`). |
| `KENTO_ADMIN_USER` | `--admin-user` | — | — | Username for HTTP Basic auth on the `/admin` diagnostics routes. See [Admin diagnostics auth](#admin-diagnostics-auth). |
| `KENTO_ADMIN_PASSWORD` | `--admin-password` | — | — | Password for HTTP Basic auth on `/admin`. **Both** user and password must be set to enable protection. |
| `KENTO_WEB_ORIGIN` | `--web-origin` | — | — | Canonical external origin for protected sync settings, e.g. `https://kento.example.com`. Required for web onboarding; forwarded headers do not establish this trust. |
| `KENTO_SYNC_ACCOUNT` | `--sync-account` | `default` | `default` | Local keystore label. Must match any existing authenticated binding; it is not the relay login or content ID. |
| `KENTO_SYNC_KEY_FILE` | `--sync-key-file` | beside DB: `sync-keys.json` | `/data/sync-keys.json` | Existing or newly created Argon2id-encrypted key file. Keep it in the persistent volume. |
| `KENTO_SYNC_KEY_PASSPHRASE` | `--sync-key-passphrase` | — | — | Optional deployment-secret unlock for unattended startup. Without it, unlock through protected sync settings after each restart. Never place it in ordinary configuration or a committed Compose file. |
| `KENTO_SYNC_BLOB_DIR` | `--sync-blob-dir` | beside DB: `blobs` | `/data/blobs` | Durable sync plaintext blob store; set explicitly when attaching a CLI library whose blobs live elsewhere. |
| `KENTO_SYNC_INTERVAL` | `--sync-interval` | `300` | `300` | Healthy background sync cadence in seconds. Transport failures back off; authentication/integrity failures stop instead of retrying indefinitely. |
| `KENTO_SYNC_ALLOW_INSECURE_LOOPBACK` | `--sync-allow-insecure-loopback` | `false` | `false` | Development-only opt-in to HTTP loopback origins. Private LAN relays still require HTTPS. |

Notes on defaults:

- **`KENTO_HOST`**: native installs default to `127.0.0.1` (loopback only);
  the Docker image overrides this to `0.0.0.0` so the mapped port works. Leave it
  at the image default unless you have a specific reason to change it.
- **`KENTO_DATA_DIR` vs `KENTO_DB`**: set `KENTO_DATA_DIR` to move the
  whole data directory; set `KENTO_DB` only if you need the database file at a
  path outside that directory.
- **`RUST_LOG`**: bump to `debug` temporarily when troubleshooting; keep `info`
  in normal operation to avoid noisy logs.

Set variables in `docker-compose.yml` under `environment:`, or pass `-e` flags to
`docker run`:

```yaml
services:
  kento:
    image: kento:latest
    environment:
      RUST_LOG: info
      KENTO_ADMIN_USER: admin
      KENTO_ADMIN_PASSWORD: ${KENTO_ADMIN_PASSWORD}
```

Reference secrets from a `.env` file (kept out of version control) rather than
hard-coding them — see [Security considerations](#security-considerations).

## Guided encrypted relay onboarding

> **Experimental authentication: NOT EXTERNALLY SECURITY-REVIEWED — DO NOT
> DEPLOY authenticated sync to production until independent review is complete.**
> The web application is a **trusted plaintext client**: its operator can access
> the local library, unlocked keys and submitted password/recovery inputs. Only
> the separate encrypted relay is zero-access to content. Browser-held key
> custody and managed zero-access web hosting are separate work.

The **Sync** navigation link opens `/admin/sync-remote`. This subtree requires
both admin Basic credentials and `KENTO_WEB_ORIGIN`, even when diagnostics
are otherwise open. Its forms use short-lived, server-side operator sessions,
CSRF tokens, same-origin checks and no-store responses. Preserve the external
Host header through your TLS proxy; arbitrary forwarded headers are not trusted.
These protections **do not authenticate the rest of the library**: keep
reverse-proxy TLS and authentication in place for the main application.

1. Unlock the local encrypted key file, or choose its password when starting
   a new file. This password is separate from the relay password.
2. Add an HTTPS relay that supports the `/v2/auth` contract. `/health` alone
   is not sufficient; a blind-only relay is explicitly refused.
3. Choose **create**, **attach existing local keys**, or **join an existing
   remote account**. Create a relay login or log in using the OPAQUE flow.
   Registration acknowledgement is not authentication or a completed attach.
4. For a new content account, view/download the real recovery code and
   acknowledge that it is saved offline **before the first content sync**.
   Attach preserves existing keys and recovery material. A fresh join must
   recover existing keys using the saved code/key package, or compare a real
   SAS on both devices and complete trusted-device approval.
5. Attach/start sync. **Connected** is reported only after an actual worker
   round has pushed, pulled and verified upload completeness. Queued, locked,
   pending approval, offline, incomplete and sign-in-required are distinct states.

OPAQUE proves control of the relay auth tenant `T`, not possession of the random
content root key. The canonical content account `C` stays unchanged in encrypted
events, signatures, enrollment and recovery. An occupied blind namespace cannot
be automatically claimed or migrated, and changing an already selected/bound
relay is not a settings-only operation. No failure silently falls back to blind
or environment credentials, adopts another library, or generates replacement keys.

**Recovery is not password reset.** If every trusted device and the recovery
material are lost, encrypted relay content cannot be recovered for you.
Resetting a relay password does not decrypt content. The UI does not offer an
unimplemented password-reset service. Anyone with the recovery material can
decrypt content; keep it offline or in a trusted password manager.

Relay passwords are consumed during register/login and never saved. Root/device
keys and rotating access/refresh tokens live in the encrypted key file. Every
successful refresh replaces the stored refresh token before exposing new access
authority. An expired/revoked credential, uncertain refresh response or failed
credential write requires fresh login; restart/“Sync now” does not replay a
known-consumed refresh token.

By default, a restart returns to **Locked**, while local library use continues.
An optional deployment-provided `KENTO_SYNC_KEY_PASSPHRASE` unlocks the same
persisted state for unattended startup; it does not bypass a required fresh
relay login. Keep the database, encrypted key file, blob directory and offline
recovery material backed up. A plaintext library export is not a key backup.
Do not run independent background daemons that mutate the same account/keystore
while reconfiguring its web worker.

For an isolated development instance only:

```sh
KENTO_ADMIN_USER=owner \
KENTO_ADMIN_PASSWORD='<local-operator-password>' \
KENTO_WEB_ORIGIN=http://127.0.0.1:3000 \
KENTO_SYNC_ALLOW_INSECURE_LOOPBACK=true \
kento-server --db-path /path/to/test-library.db
```

Use HTTPS for all non-loopback web/relay origins, including private LAN servers.
Never embed credentials in relay URLs, permit credential-bearing redirects,
disable certificate checks, or add analytics/third-party scripts to recovery pages.
The local operator explicitly authorizes the destination; this is not a public
arbitrary-URL proxy.

## Reverse proxy (TLS)

The server speaks plain HTTP and has no built-in TLS. For any access beyond
`localhost`, terminate TLS at a reverse proxy. Because kento also has no
built-in login, the reverse proxy is where you add authentication for the main
UI (for example, HTTP Basic auth).

Do **not** publish the kento HTTP port to the public internet directly. In the
examples below, the kento service does not map a host port at all — only the
proxy is exposed.

### Caddy (automatic HTTPS)

[Caddy](https://caddyserver.com/) provisions and renews Let's Encrypt
certificates automatically. This is the simplest path to HTTPS.

`docker-compose.yml`:

```yaml
services:
  kento:
    image: kento:latest
    build: .
    volumes:
      - kento-data:/data
    restart: unless-stopped
    # No host port published — only Caddy is exposed.

  caddy:
    image: caddy:2
    ports:
      - "80:80"
      - "443:443"
    volumes:
      - ./Caddyfile:/etc/caddy/Caddyfile:ro
      - caddy-data:/data
      - caddy-config:/config
    restart: unless-stopped

volumes:
  kento-data:
  caddy-data:
  caddy-config:
```

`Caddyfile` — replace `kento.example.com` with your domain (its DNS must point
at this host, and ports 80/443 must be reachable for certificate issuance):

```text
kento.example.com {
    # Require a login before proxying. Generate a hash with:
    #   docker run --rm caddy:2 caddy hash-password --plaintext 'your-password'
    basic_auth {
        youruser $2a$14$replace_with_the_generated_hash
    }

    reverse_proxy kento:3000
}
```

Caddy forwards `X-Forwarded-Proto` and related headers automatically. Bring it
up with `docker compose up -d`; the certificate is issued on first request.

> Omit the `basic_auth` block only if the instance is reachable exclusively from
> a trusted private network. On the public internet, keep authentication in
> place — kento has none of its own.

### nginx (manual certificate)

Use nginx when you already manage certificates (e.g. via `certbot`, an internal
CA, or a corporate proxy). This example assumes nginx runs on the host with
certificates already in place and kento reachable on `127.0.0.1:3000`.

```nginx
server {
    listen 80;
    server_name kento.example.com;
    # Redirect all HTTP to HTTPS.
    return 301 https://$host$request_uri;
}

server {
    listen 443 ssl;
    server_name kento.example.com;

    ssl_certificate     /etc/ssl/certs/kento.crt;
    ssl_certificate_key /etc/ssl/private/kento.key;

    # Require a login. Create the file with:
    #   htpasswd -c /etc/nginx/kento.htpasswd youruser
    auth_basic           "kento";
    auth_basic_user_file /etc/nginx/kento.htpasswd;

    location / {
        proxy_pass http://127.0.0.1:3000;

        proxy_set_header Host              $host;
        proxy_set_header X-Real-IP         $remote_addr;
        proxy_set_header X-Forwarded-For   $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;

        # Allow slow operations (feed sync, large imports) to finish.
        proxy_connect_timeout 60s;
        proxy_send_timeout    120s;
        proxy_read_timeout    120s;
    }
}
```

Certificate renewal is your responsibility with this setup. If you use certbot,
its systemd timer or cron job renews automatically; reload nginx afterward
(`nginx -s reload`) so it picks up the new certificate.

If nginx runs as its own container in the same Compose project, publish kento
on the internal Compose network only (no host `ports:` mapping) and set
`proxy_pass http://kento:3000;` using the service name.

## Data persistence

All persistent state lives under `/data` inside the container:

```text
/data/
├── kento.db             SQLite database (content, config)
├── kento.db-wal         SQLite write-ahead log (present in WAL mode)
├── kento.db-shm         SQLite shared-memory index (present in WAL mode)
└── exports/             Backup export staging area (when you create backups)
```

The `kento.db-wal` and `kento.db-shm` files are **part of the live
database**, not scratch files. They matter for backups — see below.

The Compose file mounts a named volume (`kento-data`) at `/data`, so data
survives `docker compose down && docker compose up`. The image deliberately does
**not** declare a `VOLUME` directive — you control where the data lives.

### Bind mounts and permissions

If you bind-mount a host directory instead of a named volume, that directory
must be writable by **UID 1000** — the unprivileged `kento` user the container
runs as:

```sh
mkdir -p ./data && sudo chown 1000:1000 ./data
docker run -d --name kento \
  -p 3000:3000 \
  -v "$PWD/data:/data" \
  kento:latest
```

If the UID does not match, the container fails to open or create the database
with a permission error — see [Troubleshooting](#troubleshooting).

## Backup and restore

kento includes the `kento` CLI binary in the image alongside the server, so
you can create a portable, self-contained backup archive.

### Application-level backup (recommended, while running)

`export backup` reads a consistent snapshot of the library and produces a single
ZIP that is safe to take while the server is running:

```sh
docker exec kento kento export backup --output /data/exports/backup.zip
docker cp kento:/data/exports/backup.zip ./backup.zip
```

> Note the `--output` (`-o`) flag: `export backup` takes the destination as a
> flag, not a positional argument.
>
> **At-rest security.** The archive is a **plaintext ZIP of JSON** — anyone who
> can read the file can read your whole library — and it **excludes all key
> material** (account root key, device keys). Store it somewhere you trust, and
> note that a content backup alone cannot recover an encrypted/sync-enabled
> account. For an at-rest-encrypted archive, pass `--encrypt` with a passphrase
> in `KENTO_BACKUP_PASSPHRASE`; `import backup` auto-detects the encrypted
> container and prompts for the same variable:
>
> ```sh
> docker exec -e KENTO_BACKUP_PASSPHRASE=… kento \
>   kento export backup --output /data/exports/backup.pgbak --encrypt
> ```
>
> To make full account recovery possible from a client alone, also export a
> **key package** (which passphrase-wraps the account root key) and keep it
> separate from the content backup:
>
> ```sh
> docker exec -e KENTO_KEY_PACKAGE_PASSPHRASE=… kento \
>   kento device-key export-package --output /data/exports/account.pgkey
> ```

Because the CLI inside the container reads `KENTO_DATA_DIR=/data`, it operates
on the same database the server uses — no extra flags needed.

### Volume-level backup (requires stopping the container)

Copying `/data` directly is only safe when the container is stopped, so the WAL
is checkpointed and the sidecar files are consistent:

```sh
docker compose stop
docker run --rm \
  -v kento-data:/data:ro \
  -v "$PWD":/backup \
  debian:bookworm-slim \
  tar czf /backup/kento-data-$(date +%F).tar.gz -C /data .
docker compose start
```

> **Never copy only `kento.db` while the container is running.** In WAL mode
> the most recent writes may live only in `kento.db-wal`; copying the main
> file alone yields a stale or corrupt backup. Use `export backup` (safe while
> running) or stop the container and copy the whole `/data` directory.

### Restore

Restore replaces the current database, so stop the server first. `import backup`
takes the archive path as a **positional** argument:

```sh
# Make the archive available inside the container's data dir, then stop serving.
docker cp ./backup.zip kento:/data/exports/backup.zip
docker compose stop

# Restore into the persisted volume.
docker compose run --rm kento kento import backup /data/exports/backup.zip

docker compose start
```

> For an encrypted archive (`--encrypt`), pass the same passphrase via
> `KENTO_BACKUP_PASSPHRASE` to `import backup`; it auto-detects the container:
>
> ```sh
> docker compose run --rm -e KENTO_BACKUP_PASSPHRASE=… kento \
>   kento import backup /data/exports/backup.pgbak
> ```

Verify afterward with `curl http://localhost:3000/health` and a quick look at the
UI.

## Upgrading

1. **Back up first** (see above) so you can roll back if needed.
2. Pull or rebuild the image:

   ```sh
   docker compose pull        # for a published image
   # or, when building locally:
   docker compose build --pull
   ```

3. Recreate the container:

   ```sh
   docker compose up -d
   ```

Schema migrations run automatically on startup, and the data volume persists
across container replacements. Watch the logs to confirm a clean start:

```sh
docker compose logs -f kento
```

Before a major upgrade, check the project's release notes / `CHANGELOG.md` for
any breaking changes or manual steps. Pinning a specific version tag (rather than
`latest`) makes upgrades deliberate and reproducible.

### Rollback

If an upgrade misbehaves, roll back by restoring the backup you took in step 1
onto the previous image version:

```sh
docker compose stop
# Point the image tag back to the previous version in docker-compose.yml, then:
docker compose up -d --no-start
docker compose run --rm kento kento import backup /data/exports/backup.zip
docker compose start
```

## Troubleshooting

### Container won't start / keeps restarting

Check the logs — startup errors (bad config, migration failure, unwritable data
dir) are printed there:

```sh
docker compose logs kento
# or, without Compose:
docker logs kento
```

Raise verbosity temporarily with `RUST_LOG=debug` to see more detail.

### Permission denied on the data directory

Symptom: the log shows a failure to open or create `/data/kento.db`. This
almost always means a bind-mounted host directory is not writable by UID 1000:

```sh
sudo chown -R 1000:1000 ./data
```

Named volumes (the default) don't have this problem because Docker initializes
their ownership from the image.

### Health check failing / container marked `unhealthy`

`docker ps` shows the health status in the `STATUS` column. A failing check
usually means the server isn't serving `GET /health` with HTTP 200. The endpoint
returns 503 if the database lock is poisoned (a prior panic) — restart the
container, and if it persists, check the logs for the underlying error and
consider restoring from a backup.

Probe it manually from the host:

```sh
curl -i http://localhost:3000/health
```

The container's built-in probe (`kento-server health-check`) uses the same
endpoint; no `curl`/`wget` is installed in the image.

### Database is locked

Transient "database is locked" messages under brief concurrent load are normal
and self-resolve. Persistent locking usually means the data directory is on an
unsupported network filesystem — move it to a local disk (WAL mode requires local
file locking).

### `/admin` returns 401 or is unexpectedly open

If `/admin` prompts for credentials you didn't set, or is open when you expected
it locked, review `KENTO_ADMIN_USER` / `KENTO_ADMIN_PASSWORD` — **both**
must be non-empty to enable protection. The startup logs state whether the admin
routes are protected or open.

## Security considerations

- **The main web UI has no authentication.** Anyone who can reach the port has
  full access to your library. Never expose the kento port to the public
  internet. For any non-local access, place it behind a reverse proxy that
  enforces **both** TLS and authentication (the Caddy and nginx examples above
  show HTTP Basic auth).
- **Always use TLS for non-local access.** The server is plain HTTP; terminate
  TLS at the proxy. Redirect HTTP to HTTPS.
- <a id="admin-diagnostics-auth"></a>**Protect `/admin`.** The `/admin`
  diagnostics dashboard exposes feed health, import history, and system stats.
  Set both `KENTO_ADMIN_USER` and `KENTO_ADMIN_PASSWORD` to require HTTP
  Basic auth on that subtree. If only one is set, the routes stay open and the
  server logs a warning. Note this protects only `/admin`, not the rest of the
  app — the reverse proxy is still responsible for the main UI.
- **Keep secrets out of version control.** Reference passwords and hashes from a
  `.env` file (Compose reads `.env` automatically) and add `.env` to
  `.gitignore`. Never commit credentials in `docker-compose.yml`.
- **Non-root by default.** The container runs as an unprivileged user (UID/GID
  1000), limiting the blast radius if the app is compromised. Don't override this
  with `--user 0` unless you have a specific, understood reason.
- **Keep the image current.** Rebuild/pull periodically to pick up base-image
  security updates, and back up before upgrading.

---

For the underlying design decisions (multi-stage build, WAL mode, non-root user,
health check, migrations), see
[ADR-018: Docker Deployment](adr/018-docker-deployment.md).
