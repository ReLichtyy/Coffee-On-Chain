# Image for the CoffeeOnChain backend (used by Fly.io, see fly.toml).
# Build context: this directory (backend/).

# Builder: full Debian image, it ships gcc for the C parts of the build
# (bundled SQLite, ring). sqlx 0.9 needs Rust 1.94 or newer.
FROM rust:1.100-trixie AS builder
WORKDIR /app

COPY Cargo.toml Cargo.lock ./
COPY src ./src
# Migrations are embedded at compile time by `sqlx::migrate!`.
COPY migrations ./migrations

# backend/ is its own Cargo workspace, so the root release profile
# (panic = "abort", opt-level = "z" for Wasm) does not apply here.
RUN cargo build --release --locked

# Runtime: same Debian release as the builder (glibc must match).
FROM debian:trixie-slim
# ca-certificates: the Stellar RPC client uses rustls with the system roots.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/target/release/coffee-backend /usr/local/bin/coffee-backend

# Runs as root on purpose: Fly mounts the volume at /data owned by root, and
# SQLite must create and write the database there (see fly.toml).
# Listens on 0.0.0.0:$PORT (default 8080, see src/config.rs and fly.toml).
EXPOSE 8080
CMD ["/usr/local/bin/coffee-backend"]
