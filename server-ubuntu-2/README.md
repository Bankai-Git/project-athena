# Container group: SERVER UBUNTU 2 (Core & Data Platform)

This group is the Compose project `noras-server-ubuntu-2`. It runs on the single
N.O.R.A.S. host alongside SERVER UBUNTU 1. `compose.yaml` only *includes* the
existing sub-stacks. Each sub-stack keeps its own directory and `.env`:

| Sub-stack | Sub-containers | `.env` |
|---|---|---|
| `noras-database/` | `postgres` (Core DB), `adminer` (DB web UI, `127.0.0.1:8081`), NetBox (`netbox`, `netbox-worker`, `netbox-db`, `redis`, `redis-cache`), `loki`, `fluent-bit`, `oxidized` | `noras-database/.env` |
| `noras-core/noras-monitoring/zabbix/` | `zabbix-server`, `zabbix-web` (data in N.O.R.A.S. PostgreSQL, schema `zabbix`), `zabbix-agent2` (data store monitoring) | `zabbix/.env` |
| `noras-core/` (+ `noras-monitoring/`) | `core`, `prometheus`, `grafana` | `noras-core/.env`, `noras-monitoring/.env` |

## Shared networks

Create these once per host:

```bash
docker network create noras_observability
```

```bash
docker network create noras_database
```

```bash
docker network create noras_link
```

After Zabbix has created its tables on the first start, create the curated
views once with `bash noras-database/zabbix-views/apply.sh`.

| Network | Connects |
|---|---|
| `noras_database` | N.O.R.A.S. PostgreSQL ↔ Core (schema `public`, read-write), Zabbix server/web (schema `zabbix`), Grafana (read-only) |
| `noras_observability` | Core, Zabbix, Grafana, Prometheus, Loki, NetBox, Oxidized (not PostgreSQL) |
| `noras_link` | Core ↔ Hermes (SERVER UBUNTU 1) |

## Start, stop

Run from the `NORAS` directory, on the Docker Desktop engine
(`docker context use desktop-linux`).

```bash
docker compose -f server-ubuntu-2/compose.yaml up -d --build
```

```bash
docker compose -f server-ubuntu-2/compose.yaml down
```

`down` keeps all named volumes, so data survives.

On the first start, NetBox runs its database migrations for several minutes.
Compose may report `netbox is unhealthy` and leave `netbox-worker` stopped. Run
`up -d` again once `netbox` is healthy.

Oxidized needs `router.db` in its config directory before it can stay up. Until
then it restarts in a crash loop.

## Monitoring the host itself

The containers run inside Docker Desktop's VM, so the Zabbix host
**"Zabbix server"** monitors the physical machine through **Zabbix agent 2
installed natively on the host**. An agent container would only see the VM.

- Install once with `sudo bash server-ubuntu-2/host-agent/install-zabbix-agent2.sh`.
- The agent listens on `127.0.0.1:10050` only and accepts `Server=127.0.0.1`.
- Zabbix reaches it at `host.docker.internal:10050`. Docker Desktop delivers
  those connections from host loopback.
- Checks are passive only.
- In Zabbix, the "Zabbix server" host uses a DNS interface
  `host.docker.internal:10050` with the templates *Linux by Zabbix agent* and
  *Zabbix server health*.
