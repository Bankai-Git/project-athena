# Route check for the structure page (2026-12-02)

1. `curl -s 'http://127.0.0.1:5678/webhook/noras-structure?view=canvas' > /tmp/canvas.html`
2. `python3 n8n/workflows/check/check_routes.py /tmp/canvas.html`
   → must print `overlaps 0 card hits 0 unrouted []`.

Offline (no n8n restart): build with `noras-rs/dist/n8n-build n8n/workflows`, save the code node's
`jsCode` to `<dir>/page.js`, the inventory (`docker exec n8n wget -qO- http://n8n-inventory:8080/inventory`)
to `<dir>/inv.json`, then `node n8n/workflows/check/harness.js <dir> canvas` writes `<dir>/out-canvas.html`.
