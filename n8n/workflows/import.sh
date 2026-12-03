#!/usr/bin/env bash
# Build (Rust: noras-rs n8n-build), import and publish the NORAS workflow into the running n8n
# container, then restart n8n so the published webhook is registered.
# Run from the NORAS directory: bash n8n/workflows/import.sh
set -euo pipefail
cd "$(dirname "$0")"
../../noras-rs/dist/n8n-build . >/dev/null
docker cp noras-structure.json n8n:/tmp/noras-structure.json
docker exec n8n n8n import:workflow --input=/tmp/noras-structure.json
docker exec n8n n8n publish:workflow --id=norasStructure01
docker restart n8n >/dev/null
echo "Published. Open http://localhost:5678/webhook/noras-structure"
