# Observability

Three signals, one correlation key per request.

| Signal | Where | Format |
|---|---|---|
| Logs | stdout | JSON (`LOG_FORMAT=json`) or human (`pretty`) |
| Traces | OTLP/HTTP → `OTEL_EXPORTER_OTLP_ENDPOINT` | OpenTelemetry, W3C Trace Context |
| Metrics | `GET :9090/metrics` (admin port) | Prometheus text |

## Correlation

Every request gets:

- **`request_id`** — taken from the caller's `x-request-id` header (≤128 chars),
  otherwise a new UUIDv7. Returned in the `x-request-id` response header for
  HTTP and in response metadata for gRPC.
- **`trace_id`** — continues the caller's trace if a `traceparent` header is
  present, otherwise starts a new one.

Both are fields on the request span, so **every log line emitted while handling
the request carries them**, including logs from `biz` and `data`:

```json
{"timestamp":"…","level":"ERROR","message":"storage failure","error":"database is locked",
 "span":{"request_id":"01a2…","trace_id":"4bf92f35…","http.route":"/v1/notes/{id}","protocol":"http"}}
```

To debug a report: get the `x-request-id` from the client, search logs for it,
take the `trace_id`, open it in Jaeger/Tempo.

## Access log

One line per request, at completion:

| Outcome | Level | Message |
|---|---|---|
| 2xx / gRPC `OK` | `INFO` (probes: `DEBUG`) | `request completed` |
| 4xx / client gRPC codes | `WARN` | `request rejected` |
| 5xx / `INTERNAL`, `UNKNOWN`, `UNAVAILABLE`, `DATA_LOSS`, `DEADLINE_EXCEEDED` | `ERROR` | `request failed` |

Fields: `status`, `latency_ms`, plus the span fields above. Server errors also
set `otel.status_code=ERROR` so they show red in the trace UI.

## Traces

Span tree for one request:

```
GET /v1/notes/{id}                      server/middleware/request_context.rs
└─ get                                  biz/usecase.rs        (#[instrument])
   └─ find  db.system=sqlite …          data/note_repo.rs     (#[instrument])
```

- Sampling: `TRACE_SAMPLE_RATIO` for new traces; if the caller's trace is
  sampled, ours is too (`ParentBased`).
- With no `OTEL_EXPORTER_OTLP_ENDPOINT`, trace IDs are still generated and logged;
  nothing is exported.
- Local: `make up`, then open http://localhost:16686.

Add a span to new code with `#[tracing::instrument(skip_all, fields(...))]`.
Use `skip_all` and list fields explicitly — never record request bodies,
tokens or personal data.

## Metrics

| Metric | Type | Labels |
|---|---|---|
| `server_requests_total` | counter | `protocol`, `method`, `route`, `status` |
| `server_request_duration_seconds` | histogram | same |

- `route` is the **template** (`/v1/notes/{id}`) or the gRPC method
  (`/notes.v1.NotesService/GetNote`); unknown paths become `unmatched`. Raw IDs
  never appear in labels.
- `status` is the HTTP status code or the gRPC code name (`Ok`, `NotFound`, …).

Starter PromQL:

```promql
sum by (route) (rate(server_requests_total[5m]))                                   # traffic
sum by (route) (rate(server_requests_total{status=~"5..|Internal|Unavailable"}[5m])) # errors
histogram_quantile(0.99, sum by (le, route) (rate(server_request_duration_seconds_bucket[5m])))  # p99
```

Add a business metric with the `metrics` crate (`metrics::counter!("notes_created_total").increment(1)`);
it appears on `/metrics` automatically. Keep label values to a small fixed set.

## Health

| Probe | HTTP | gRPC | Meaning |
|---|---|---|---|
| Liveness | `GET /livez` | — | Process is up. Never checks dependencies. |
| Readiness | `GET /readyz` | `grpc.health.v1.Health/Check` | Database reachable and not draining. |

Point Kubernetes `livenessProbe` at `/livez` and `readinessProbe` at `/readyz`.
