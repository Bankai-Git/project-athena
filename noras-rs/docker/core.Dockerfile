# N.O.R.A.S. Core (Rust): API + jobs, the Discord bot and migrations in one static binary.
# Build context: noras-rs (run ./build.sh first; the binary is dist/noras-core).
FROM debian:13-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates tzdata && rm -rf /var/lib/apt/lists/*
COPY dist/noras-core /usr/local/bin/noras-core
EXPOSE 8000
ENTRYPOINT ["/usr/local/bin/noras-core"]
CMD ["serve"]
