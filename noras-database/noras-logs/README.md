# N.O.R.A.S. Log Services

Fluent Bit and Loki run as separate containers, independent of N.O.R.A.S. Core
and PostgreSQL. Prometheus and Grafana are defined separately in
`noras-core/noras-monitoring/compose.yaml` and join the same observability network.

## Local collection

From the `NORAS` directory:

```bash
docker compose -f noras-database/noras-logs/compose.yaml up -d
```

N.O.R.A.S. Syslog ingestion uses TCP only. Fluent Bit accepts RFC 5424 on port
`1514` and RFC 3164 on port `5514`; both listeners use TCP. The default bind
address is loopback for local development. Set `SYSLOG_BIND_ADDRESS` to the
host's intended network address when configuring devices; configure firewall
access separately.

The collector sends logs to Loki with only `job` and `source_type` labels.
Device identity, process, timestamp, and message remain in each JSON log line,
avoiding per-device high-cardinality labels. Fluent Bit uses a filesystem
buffer, pauses inputs at its in-memory chunk limit, and retries Loki output.

Loki stores raw logs in its own persistent volume with a 30-day initial
retention setting. Review and adjust this development default to match the
operational retention policy. Incident evidence should reference the source
record and reflect whether it is available, archived, or expired/deleted.

## Core log intelligence

`noras-rs/crates/noras-core/src/log_intelligence/` (Rust, `mod.rs`) converts a selected syslog
record into a normalized structure and marks timestamps that had to fall back
to collector receive time. Source identity and message contents are treated as
untrusted data.

The same module compares event counts with prior windows using explicitly
supplied settings. It emits an observation with the event IDs used as evidence;
it does not create or update Incidents. On startup, Core rebuilds its in-memory
baseline from selected log Events persisted in PostgreSQL within the configured
baseline window. A caller can submit only a selected, pre-normalized record to
`POST /log-intelligence/selected`; Core stores it as an Event and returns any
pattern observation without creating an Incident.
