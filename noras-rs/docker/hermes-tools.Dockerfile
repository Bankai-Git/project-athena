# hermes-tools (Rust). Build context: noras-rs (run ./build.sh first).
# psql reads /etc/postgresql-common/pg_service.conf (mounted); ssh is the practical-exam client.
FROM debian:13-slim
RUN apt-get update && apt-get install -y --no-install-recommends postgresql-client openssh-client ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY dist/hermes-tools /usr/local/bin/hermes-tools
EXPOSE 8650
ENTRYPOINT ["/usr/local/bin/hermes-tools"]
