# hermes-sandbox: where Hermes' terminal, file tools and execute_code run (2026-12-02, user
# decision "ใช้แค่ Cache / ล้างทุกครั้งที่ restart / sandbox ไม่ต้องออก internet").
# Hermes reaches it with its ssh terminal backend (Hermes v0.23.1 tools/environments/ssh.py).
# It never sees Hermes' own data (/opt/data), runs sshd as an unprivileged user, and sits only
# on an internal network (no internet). Home and /workspace are tmpfs, wiped at every restart.
FROM debian:bookworm-slim

RUN apt-get update \
 && apt-get install -y --no-install-recommends openssh-server bash coreutils tar gzip curl \
      postgresql-client python3 procps less grep sed findutils \
 && rm -rf /var/lib/apt/lists/* \
 && groupadd -g 10001 sandbox \
 && useradd -u 10001 -g 10001 -d /home/sandbox -s /bin/bash -M sandbox \
 && mkdir -p /etc/sandbox/ssh /workspace \
 # host key made at build time and owned by the sshd user (sshd runs unprivileged); noras-setup
 # sandbox-keys pins its public half in Hermes' known_hosts
 && ssh-keygen -q -t ed25519 -N '' -f /etc/sandbox/ssh/ssh_host_ed25519_key \
 && chown -R sandbox:sandbox /etc/sandbox/ssh \
 && chmod 600 /etc/sandbox/ssh/ssh_host_ed25519_key

COPY docker/hermes-sandbox-sshd_config /etc/sandbox/sshd_config

USER sandbox
EXPOSE 2222
CMD ["/usr/sbin/sshd", "-D", "-e", "-f", "/etc/sandbox/sshd_config"]
