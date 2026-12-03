# Hermes Agent + PostgreSQL client, so the agent can query the N.O.R.A.S.
# databases and its cache with psql (service names in /etc/postgresql-common/pg_service.conf).
FROM nousresearch/hermes-agent:latest@sha256:276d44685c65c0cb2a25f190b63c65c8906f9dc76486fb1c05ae71b5826bda08
RUN apt-get update \
 && apt-get install -y --no-install-recommends postgresql-client \
 && rm -rf /var/lib/apt/lists/*
