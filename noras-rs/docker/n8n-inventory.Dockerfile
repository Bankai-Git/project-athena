# n8n-inventory (Rust). Build context: noras-rs (run ./build.sh first).
FROM debian:13-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY dist/n8n-inventory /usr/local/bin/n8n-inventory
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/n8n-inventory"]
