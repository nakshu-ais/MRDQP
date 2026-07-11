# syntax=docker/dockerfile:1.7

# ---------- Build stage ----------
FROM rust:1-slim-bookworm AS build

WORKDIR /src

# Native deps for sqlx-sqlite (bundles its own sqlite, but pkg-config helps),
# ring/argon2 (cc), and openssl-less rustls builds.
RUN apt-get update && apt-get install -y --no-install-recommends \
        pkg-config \
        libssl-dev \
        ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# Cache dependencies: copy manifests, build a dummy main to prime target/.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && \
    cargo build --release --locked && \
    rm -rf src target/release/deps/market_risk_backend*

# Real sources
COPY src ./src
COPY migrations ./migrations

RUN cargo build --release --locked

# ---------- Runtime stage ----------
FROM debian:bookworm-slim AS runtime

RUN apt-get update && apt-get install -y --no-install-recommends \
        ca-certificates \
        curl \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

# Non-root user
RUN useradd --system --create-home --home /app --shell /usr/sbin/nologin app \
    && mkdir -p /app/data /app/data/inbox/NSE/TRADE /app/data/inbox/NSE/CORPBOND /app/data/inbox/NSE/WDM_MASTER \
    && chown -R app:app /app

COPY --from=build /src/target/release/market_risk_backend /usr/local/bin/market_risk_backend
# Migrations are embedded at compile time via sqlx::migrate!(), but keep a copy
# on disk for humans who want to inspect them.
COPY --from=build /src/migrations /app/migrations

USER app

ENV DATABASE_URL=sqlite:///app/data/market_risk.db?mode=rwc \
    BIND_ADDR=0.0.0.0:8080 \
    RUST_LOG=info,market_risk_backend=debug,sqlx=warn,tower_http=info

EXPOSE 8080

HEALTHCHECK --interval=10s --timeout=3s --start-period=15s --retries=3 \
    CMD curl -fsS http://localhost:8080/health || exit 1

CMD ["/usr/local/bin/market_risk_backend"]
