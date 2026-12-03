#!/usr/bin/env bash
# Build every N.O.R.A.S. Rust program as a static binary into dist/ (used by the Dockerfiles).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
"$here/cargo.sh" build --release --target x86_64-unknown-linux-musl "$@"
mkdir -p "$here/dist"
docker run --rm -v noras-rs-target:/t -v "$here/dist:/d" alpine sh -c \
  "for f in /t/x86_64-unknown-linux-musl/release/*; do [ -f \"\$f\" ] && [ -x \"\$f\" ] && cp \"\$f\" /d/; done; chown -R $(id -u):$(id -g) /d"
ls -la "$here/dist"
