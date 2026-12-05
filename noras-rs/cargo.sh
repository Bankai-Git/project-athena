#!/usr/bin/env bash
# Run cargo in the builder container. The source is mounted read-write; the registry and the
# target dir live in Docker volumes (never in Dropbox: build output is several GB).
#   ./cargo.sh test            ./cargo.sh build --release --target x86_64-unknown-linux-musl
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
docker image inspect noras-rs-builder:1.91 >/dev/null 2>&1 \
  || docker build -q -t noras-rs-builder:1.91 -f "$here/docker/builder.Dockerfile" "$here/docker" >/dev/null
exec docker run --rm -i -u "$(id -u):$(id -g)" -e HOME=/tmp -e CARGO_HOME=/cargo \
  -v noras-rs-cargo:/cargo -v noras-rs-target:/target -v "$here:/src" -v "$here/../server-ubuntu-1/hermes/skills:/policy-skills:ro" -e NORAS_POLICY_SKILLS=/policy-skills \
  noras-rs-builder:1.91 cargo "$@"
