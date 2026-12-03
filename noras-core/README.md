# N.O.R.A.S. Core

N.O.R.A.S. Core, version `0.0.1`. The API receives and validates events without
Hermes, Ollama, or an LLM. PostgreSQL is a separate service managed in
`../noras-database`.

Core is a sub-container of Container group SERVER UBUNTU 2 on the single N.O.R.A.S. host (`server-ubuntu-2/`). Core's
container applies the checked-in Alembic migrations at startup, then starts the
API. Network devices are polled by Zabbix over SNMP; Zabbix sends problem,
recovery, and update alerts to Core by webhook, and Core stores them as Events
in PostgreSQL (see `noras-monitoring/README.md`).

## Development

Create `noras-database/.env` from `.env.example` and replace both password
placeholders. From the `NORAS` directory, start the database stack, install the
dependencies, apply migrations, then start the local API:

```bash
docker compose --env-file noras-database/.env -f noras-database/compose.yaml up -d
set -a
. noras-database/.env
set +a
source .venv/bin/activate
python -m pip install -r noras-core/requirements.txt
cd noras-core
alembic upgrade head
uvicorn main:app --host 127.0.0.1 --port 8000
```

The API binds to loopback by default because authentication and deployment
network policy have not been implemented yet. Interactive API documentation is
available at `/docs` while the service is running.

## Deployment (Container group SERVER UBUNTU 2)

Copy `noras-core/.env.example` to `noras-core/.env` and set `ZABBIX_WEBHOOK_TOKEN`
and `ZABBIX_TIMEZONE`; the Zabbix webhook endpoint stays disabled (`503`) until
the token is set. Core is started together with PostgreSQL, Zabbix, and
monitoring as one Compose project (see `server-ubuntu-2/README.md`). Core applies
the checked-in Alembic migrations before starting the API. It joins
`noras_database` (PostgreSQL), `noras_observability` (Zabbix webhooks), and
`noras_link` (Hermes in SERVER UBUNTU 1).

```bash
docker compose -f server-ubuntu-2/compose.yaml up -d --build
```

## Endpoints

### `GET /health`

Checks Core and PostgreSQL connectivity. Returns `200` when both are healthy,
and `503` when the database is unconfigured or unavailable.

### `POST /events`

Accepts a JSON event with `source`, `source_event_id`, `event_type`,
timezone-aware `occurred_at`, and object-valued `payload`.

- `201 Created`: a new event was accepted.
- `200 OK`: the same event was already accepted for that source and event ID.
- `409 Conflict`: that source and event ID were previously used for different
  event data.
- `422 Unprocessable Entity`: the event failed validation.

Deduplication uses `(source, source_event_id)` with a database unique constraint.
A replay is considered the same event when its normalized event fields and
payload match. Events persist in PostgreSQL across Core restarts.

### `POST /integrations/zabbix/events`

Receives alerts from the Zabbix *N.O.R.A.S. Core* webhook media type
(`noras-monitoring/zabbix/media-types/noras-core-webhook.yaml`). Requires
`Authorization: Bearer <ZABBIX_WEBHOOK_TOKEN>`. Each delivery becomes an Event
with source `zabbix` and type `zabbix.problem`, `zabbix.recovery`, or
`zabbix.problem_update`; `{EVENT.DATE}`/`{EVENT.TIME}` are interpreted in
`ZABBIX_TIMEZONE`.

- `201 Created` / `200 OK`: stored, or a retried delivery already stored.
- `401 Unauthorized`: missing or wrong token.
- `422 Unprocessable Entity`: the body failed validation.
- `503 Service Unavailable`: token not configured or database unavailable.

## Tests

```bash
cd noras-core
PYTHONPATH=. ../.venv/bin/python -m unittest discover -s tests
```
