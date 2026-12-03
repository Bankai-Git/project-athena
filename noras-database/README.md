# N.O.R.A.S. Database

N.O.R.A.S. Database is a logical group of independent data services. Services
run in separate containers from N.O.R.A.S. Core and, on the single host, are
sub-containers of Container group SERVER UBUNTU 2 (`server-ubuntu-2/compose.yaml`).
PostgreSQL shares the external `noras_database` network with Core. PostgreSQL is the first service;
Loki, Prometheus, NetBox, Oxidized, and future services can be added separately.

## PostgreSQL

1. Copy `.env.example` to `.env` and replace both password placeholders. Use
   simple URL-safe characters in the local development passwords because
   `DATABASE_URL` contains the application password.
2. From the `NORAS` directory, start only PostgreSQL:

   ```bash
   docker network create noras_database
   docker network create noras_observability
   docker compose --env-file noras-database/.env -f noras-database/compose.yaml up -d postgres
   ```

3. Install Core dependencies and apply the schema from `noras-core`:

   ```bash
   set -a
   . noras-database/.env
   set +a
   source .venv/bin/activate
   cd noras-core
   python -m pip install -r requirements.txt
   alembic upgrade head
   ```

The database port is bound to host loopback at `127.0.0.1:54329`. PostgreSQL
data is kept in the named `noras_postgres_data` volume. The Core connects using
the restricted `noras_core` database role; the `postgres` role is reserved for
initialization.

The initial schema contains Events, Incidents, Audit Records, Learning Records
and immutable Learning Revisions, plus Outbox Records. Event deduplication is
enforced by a unique constraint on `(source, source_event_id)`. Learning history
is retained by revision records; no automatic retention policy is applied to
learning data.
