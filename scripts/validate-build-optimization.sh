#!/usr/bin/env bash

set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${repo_root}"

failures=0

fail() {
    printf 'ERROR: %s\n' "$1" >&2
    failures=$((failures + 1))
}

assert_absent() {
    local pattern="$1"
    shift
    if grep -Fq -- "${pattern}" "$@"; then
        fail "unexpected '${pattern}' in $*"
    fi
}

assert_present() {
    local pattern="$1"
    local file="$2"
    if ! grep -Fq -- "${pattern}" "${file}"; then
        fail "missing '${pattern}' in ${file}"
    fi
}

# rdkafka-sys builds its bundled library through Cargo. Compiling and copying a
# second system librdkafka adds substantial work and makes the runtime less portable.
dockerfiles=(Dockerfile Dockerfile.base backend/Dockerfile.dev)
assert_absent "git clone --depth 1 --branch v2.10.0" "${dockerfiles[@]}"
assert_absent "COPY --from=backend-builder /usr/local/lib/librdkafka" Dockerfile
assert_absent "pkg-config --modversion rdkafka" "${dockerfiles[@]}"
assert_absent "PKG_CONFIG_PATH=/usr/local/lib/pkgconfig" "${dockerfiles[@]}"
assert_absent "LD_LIBRARY_PATH=/usr/local/lib" "${dockerfiles[@]}"

# PR validation must run each architecture natively. QEMU is retained only for
# the release manifest build until publishing is split into native jobs.
assert_present "runner: ubuntu-24.04-arm" .github/workflows/docker-image.yml
qemu_steps="$(grep -Fc 'uses: docker/setup-qemu-action@v3' .github/workflows/docker-image.yml || true)"
if [[ "${qemu_steps}" != "1" ]]; then
    fail "expected one release-only QEMU setup step, found ${qemu_steps}"
fi

# A push to main publishes the image and must not first repeat the PR matrix.
assert_present "if: github.event_name != 'push'" .github/workflows/docker-image.yml
assert_present "needs: [validate-compose]" .github/workflows/docker-image.yml

# Reuse the immutable dependency image published from main. Dependency-changing
# PRs safely fall back to the local base stage until main publishes their hash.
assert_present "scripts/backend-base-image-ref.sh" .github/workflows/docker-image.yml
assert_present 'BACKEND_BASE_IMAGE=${{ steps.backend_base.outputs.image }}' .github/workflows/docker-image.yml
assert_present "if: steps.backend_base.outputs.exists != 'true'" .github/workflows/docker-image.yml
if [[ ! -f scripts/backend-base-image-ref.sh ]]; then
    fail "scripts/backend-base-image-ref.sh does not exist"
fi

# Keep runtime-only nginx changes outside the React source-copy cache boundary.
assert_present "COPY docker/nginx.single-container.conf" Dockerfile
if [[ ! -f docker/nginx.single-container.conf ]]; then
    fail "docker/nginx.single-container.conf does not exist"
fi

# This unused direct dependency pins a third Smithy HTTP version into the graph.
assert_absent "aws-smithy-http =" backend/Cargo.toml

# Preserve dependency caches on shutdown and rebuild once per source change.
assert_absent 'down --volumes' scripts/bootstrap.sh
assert_absent '"--delay", "2000"' backend/Dockerfile.dev
assert_absent '"-x", "check"' backend/Dockerfile.dev
assert_present '"--watch", "crates"' backend/Dockerfile.dev

# Each workspace manifest must participate in the dependency image cache key.
assert_present 'backend/crates/*/Cargo.toml' scripts/backend-base-image-ref.sh
for manifest in backend/crates/*/Cargo.toml; do
    assert_present "COPY $manifest " Dockerfile.base
    assert_present "COPY $manifest " Dockerfile
done
assert_present 'COPY backend/crates ' Dockerfile
assert_present 'COPY crates ' backend/Dockerfile.dev
assert_present 'COPY crates ' backend/Dockerfile.test

# The integration stack mounts its own debug target. A release build in its
# base image would compile the entire SDK without making the tests faster.
assert_present 'AS tools' Dockerfile.base
assert_present 'target: tools' .github/workflows/ci.yml
assert_present 'cargo nextest run --locked --profile ci --features integration-tests' docker-compose.local.yml

if ((failures > 0)); then
    exit 1
fi

printf 'Build optimization invariants passed.\n'
