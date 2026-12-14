# syntax=docker/dockerfile:1.7

ARG RUST_VERSION=1.94
ARG SCCACHE_VERSION=0.14.0
ARG CARGO_BUILD_JOBS=4
ARG BACKEND_BASE_IMAGE=backend-base-local

# Combined Dockerfile for Mayyam Frontend + Backend
# Multi-stage build: Frontend (React) + Backend (Rust) + Final (Nginx + API)

# ===== FRONTEND BUILD STAGE =====
FROM node:20-alpine AS frontend-builder

WORKDIR /app/frontend

# Copy frontend package files
COPY frontend/package*.json ./

# Install frontend dependencies
RUN npm ci --legacy-peer-deps

# Copy frontend source
COPY frontend/ ./

# Build the React application
RUN npm run build

# ===== BACKEND BASE FALLBACK STAGE =====
FROM rust:${RUST_VERSION}-slim-bookworm AS backend-base-local

ARG TARGETARCH
ARG SCCACHE_VERSION
ARG CARGO_BUILD_JOBS

WORKDIR /usr/src/app

ENV RUSTC_WRAPPER=/usr/local/cargo/bin/sccache \
    CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS} \
    SCCACHE_DIR=/var/cache/sccache \
    SCCACHE_CACHE_SIZE=10G

RUN --mount=type=cache,target=/var/cache/apt,sharing=locked \
    --mount=type=cache,target=/var/lib/apt,sharing=locked \
    set -eux; \
    apt-get update; \
    apt-get install -y --no-install-recommends \
        pkg-config \
        libssl-dev \
        build-essential \
        zlib1g-dev \
        curl \
        ca-certificates \
        git \
        cmake \
        g++; \
    arch="${TARGETARCH:-$(dpkg --print-architecture)}"; \
    case "${arch}" in \
        amd64|x86_64) sccache_arch="x86_64-unknown-linux-musl" ;; \
        arm64|aarch64) sccache_arch="aarch64-unknown-linux-musl" ;; \
        *) echo "Unsupported architecture: ${arch}" >&2; exit 1 ;; \
    esac; \
    curl -LsSf "https://github.com/mozilla/sccache/releases/download/v${SCCACHE_VERSION}/sccache-v${SCCACHE_VERSION}-${sccache_arch}.tar.gz" | tar zxf - -C /tmp; \
    mv "/tmp/sccache-v${SCCACHE_VERSION}-${sccache_arch}/sccache" /usr/local/cargo/bin/; \
    rm -rf /tmp/sccache* /var/lib/apt/lists/*

RUN sccache --version

COPY backend/compat ./compat/
COPY backend/Cargo.toml backend/Cargo.lock ./
COPY backend/crates/aws-inventory/Cargo.toml crates/aws-inventory/
COPY backend/crates/kafka-inventory/Cargo.toml crates/kafka-inventory/
COPY backend/crates/mysql-inventory/Cargo.toml crates/mysql-inventory/
COPY backend/crates/posture/Cargo.toml crates/posture/

RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/usr/local/cargo/git,sharing=locked \
    --mount=type=cache,target=/var/cache/sccache,sharing=locked \
    set -e; \
    for package in crates/*; do \
        mkdir -p "$package/src"; \
        touch "$package/src/lib.rs"; \
    done; \
    mkdir -p src/bin && \
    echo "pub fn dummy() {}" > src/lib.rs && \
    echo "fn main() {}" > src/main.rs && \
    echo "fn main() {}" > src/bin/hash_password.rs && \
    echo "fn main() {}" > src/bin/temp_hash.rs && \
    sccache --zero-stats && \
    cargo build --release --locked --bin mayyam && \
    (sccache --show-stats || true)

RUN rm -rf src crates \
           target/release/deps/libmayyam* \
           target/release/deps/mayyam* \
           target/release/mayyam* \
           target/release/.fingerprint/mayyam*

# ===== BACKEND BUILD STAGE =====
FROM ${BACKEND_BASE_IMAGE} AS backend-builder

ARG CARGO_BUILD_JOBS

WORKDIR /usr/src/app

ENV CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS}

COPY backend/compat ./compat/
COPY backend/Cargo.toml backend/Cargo.lock ./
COPY backend/crates ./crates/
COPY backend/src ./src/
COPY backend/migrations ./migrations/
COPY backend/config.default.yml backend/config.yml ./

RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/usr/local/cargo/git,sharing=locked \
    --mount=type=cache,target=/var/cache/sccache,sharing=locked \
    sccache --zero-stats && \
    cargo build --release --locked --bin mayyam && \
    (sccache --show-stats || true)

# Strip binary
RUN strip target/release/mayyam

# ===== RUNTIME STAGE =====
FROM debian:bookworm-slim

# Install nginx and runtime deps
RUN apt-get update && \
    apt-get install -y --no-install-recommends \
        nginx \
        bash \
        ca-certificates \
        libssl3 \
        zlib1g \
        curl && \
    rm -f /etc/nginx/sites-enabled/default /etc/nginx/sites-available/default && \
    rm -rf /var/lib/apt/lists/*

# Create app directory
WORKDIR /app

# Copy backend binary and configs
COPY --from=backend-builder /usr/src/app/target/release/mayyam /app/mayyam
COPY --from=backend-builder /usr/src/app/config.default.yml /app/config.default.yml
COPY --from=backend-builder /usr/src/app/config.yml /app/config.yml

# Copy frontend build output
COPY --from=frontend-builder /app/frontend/build /usr/share/nginx/html

# Copy single-container nginx config
COPY docker/nginx.single-container.conf /etc/nginx/conf.d/default.conf

# Create non-root user for backend
RUN useradd --create-home --shell /bin/bash appuser && \
    chown -R appuser:appuser /app

# Copy startup script
COPY docker/start-container.sh /start.sh
RUN chmod +x /start.sh

# Runtime config
ENV RUST_LOG=info

# Expose ports
EXPOSE 80 8080

# Health check
HEALTHCHECK --interval=30s --timeout=10s --start-period=5s --retries=3 \
    CMD curl -f http://127.0.0.1:8080/health || exit 1

# Start both services
CMD ["/start.sh"]
