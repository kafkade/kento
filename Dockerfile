# syntax=docker/dockerfile:1

# ----------------------------------------------------------------------
# Builder stage: compile the web server and CLI binaries in release mode.
# The Rust version matches the workspace pin in rust-toolchain.toml.
# ----------------------------------------------------------------------
FROM rust:1.100-bookworm AS builder

WORKDIR /build

# Copy the full workspace. BuildKit cache mounts below keep the compiled
# dependency graph (cargo registry + target dir) warm across rebuilds, so a
# source-only change does not recompile every dependency.
COPY . .

RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build/target \
    set -eux; \
    cargo build --release -p kento-server -p kento-cli; \
    cp target/release/kento-server /usr/local/bin/kento-server; \
    cp target/release/kento /usr/local/bin/kento

# ----------------------------------------------------------------------
# Runtime stage: minimal Debian image with only the binaries and CA certs.
# SQLite is statically linked via rusqlite/bundled, so no libsqlite3 needed.
# ----------------------------------------------------------------------
FROM debian:bookworm-slim

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# Run as an unprivileged user (UID/GID 1000).
RUN groupadd -g 1000 kento \
    && useradd -u 1000 -g kento -m -s /usr/sbin/nologin kento

COPY --from=builder /usr/local/bin/kento-server /usr/local/bin/kento-server
COPY --from=builder /usr/local/bin/kento /usr/local/bin/kento

# Data directory for the SQLite database and exports, owned by the app user.
# Mount a volume here in Compose / `docker run` for persistence.
RUN mkdir -p /data && chown kento:kento /data

USER kento

EXPOSE 3000

# Bind to all interfaces inside the container (the binary defaults to
# 127.0.0.1 for native installs). Data lives under /data.
ENV KENTO_HOST=0.0.0.0 \
    KENTO_PORT=3000 \
    KENTO_DATA_DIR=/data \
    RUST_LOG=info

# Built-in health probe avoids needing curl/wget in the image.
HEALTHCHECK --interval=30s --timeout=5s --retries=3 --start-period=10s \
    CMD ["kento-server", "health-check", "--url", "http://127.0.0.1:3000/health"]

CMD ["kento-server"]
