FROM node:22-bookworm-slim AS ui
WORKDIR /ui
COPY frontend/package*.json ./
RUN --mount=type=cache,target=/root/.npm npm ci --ignore-scripts --legacy-peer-deps --no-fund --no-audit
COPY frontend/ ./
ENV CI=true REACT_APP_API_URL=""
RUN npm test -- --watchAll=false && npm run build

FROM rust:1.94-slim-bookworm AS api
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential ca-certificates cmake libssl-dev lld pkg-config zlib1g-dev \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /api
COPY backend/ ./
ARG VPS_BUILD=0
# A git archive may have older mtimes than the persistent Cargo target.
# Refresh local crate inputs only on a BuildKit cache miss.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/api/target \
    if [ "$VPS_BUILD" = 1 ]; then \
      printf '\n[profile.release.package.aws-sdk-ec2]\nopt-level=0\ncodegen-units=256\n' >> .cargo/config.toml; \
      find src crates compat migrations -type f -exec touch {} +; \
    fi && \
    cargo rustc --release --locked -j 2 --bin mayyam -- -C link-arg=-fuse-ld=lld \
    && strip -o /mayyam target/release/mayyam

# Export only inputs consumed by the common runtime image.
FROM scratch
COPY --from=ui /ui/build /frontend/build
COPY --from=api /mayyam /deploy/out/mayyam
COPY deploy/Dockerfile deploy/Dockerfile.dockerignore deploy/start deploy/nginx.conf /deploy/
