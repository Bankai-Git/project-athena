# hermes-sandbox-gate (2026-12-02 review): the only thing that joins Hermes and the sandbox.
# Hermes no longer shares a network with the sandbox, so code running in the sandbox cannot reach
# Hermes' dashboard (no login rate limit in Hermes v0.23.1) or its API. The gate forwards:
#   - TCP 2222 -> the sandbox sshd (Hermes' ssh terminal backend; same host key, pass-through)
#   - HTTP 3100 -> Loki, GET only (the sandbox can read logs but not push or delete them)
FROM debian:bookworm-slim

RUN apt-get update \
 && apt-get install -y --no-install-recommends nginx-light libnginx-mod-stream \
 && rm -rf /var/lib/apt/lists/* /etc/nginx/sites-enabled /etc/nginx/conf.d

COPY docker/hermes-sandbox-gate-nginx.conf /etc/nginx/nginx.conf

USER www-data
EXPOSE 2222 3100
CMD ["nginx", "-g", "daemon off;"]
