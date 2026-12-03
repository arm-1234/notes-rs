# Production readiness

## Included

| Area | What | Where |
|---|---|---|
| Config | Env vars, validated at startup with named errors; fails fast | `server/src/config.rs`, `.env.example` |
| Logging | Structured JSON, request/trace IDs on every line, level by outcome | `server/src/telemetry/`, `middleware/request_context.rs` |
| Tracing | OpenTelemetry, W3C propagation on HTTP and gRPC, ratio sampling, spans per layer | `server/src/telemetry/` |
| Metrics | Prometheus RED metrics on a separate admin port, bounded labels | `server/src/telemetry/metrics.rs`, `admin.rs` |
| Health | `/livez`, `/readyz`, gRPC health, reflection | `server/src/http/health.rs`, `grpc.rs` |
| Shutdown | SIGTERM → withdraw readiness → drain with deadline → flush | `server/src/main.rs`, `lifecycle.rs` |
| Resilience | Request timeout, body/message size limit, panic → 500, DB acquire + busy timeouts | `server/src/middleware/`, `data/src/lib.rs` |
| Errors | One error model; internal details logged, never returned | `biz/error.rs`, `service/error.rs`, `server/http/error.rs` |
| API contract | `buf lint` + `buf breaking` on every PR | `buf.yaml`, `.github/workflows/ci.yml` |
| Supply chain | `cargo deny`: licenses, advisories, sources; `--locked` builds | `deny.toml` |
| Code quality | rustfmt, clippy `-D warnings`, `unsafe` forbidden, no `unwrap/expect/panic` outside tests | `Cargo.toml` `[workspace.lints]` |
| Packaging | Multi-stage Docker, distroless, non-root; image built and smoke-tested in CI | `Dockerfile`, `.github/workflows/ci.yml` |

## Not included — decide per project

| Gap | Why it is not here | Recommended route |
|---|---|---|
| **Authentication / authorization** | Depends on your identity provider | A tower layer in `server/src/middleware/` that validates the bearer token and puts the principal in request extensions; both protocols pass through it. Authorize in `biz`. |
| **PostgreSQL** | SQLite keeps the reference self-contained | Switch the sqlx feature to `postgres`, change `data/`; `biz` and above do not change. Use `testcontainers` for repo tests. |
| **Rate limiting** | Usually belongs at the gateway / load balancer | If needed in-process: `tower_governor` keyed by principal. |
| **TLS** | Terminated at the load balancer / mesh in most setups | `axum-server` with rustls if the service must terminate TLS itself. |
| **OpenAPI** | Optional | `protoc-gen-openapi` against `proto/` (the `google.api.http` options are already there), or `tonic-rest-openapi`. |
| **Secrets** | Platform specific | Inject as env vars from your secret manager; never commit `.env`. |
| **Idempotency keys** | Only some APIs need them | Header + unique table, checked in `biz`. |
| **Outbound clients** | None yet | Use `reqwest`/tonic clients with timeouts, and inject `traceparent` via `opentelemetry-http`. |

## Deploy checklist

- [ ] `LOG_FORMAT=json`, `RUST_LOG` without `debug` for third-party crates
- [ ] `OTEL_EXPORTER_OTLP_ENDPOINT` points at your collector; `TRACE_SAMPLE_RATIO` set for traffic volume
- [ ] Prometheus scrapes port `9090`; port `9090` is not exposed publicly
- [ ] Liveness → `/livez`, readiness → `/readyz`; `terminationGracePeriodSeconds` > `SHUTDOWN_TIMEOUT_SECS`
- [ ] `CORS_ALLOWED_ORIGINS` lists only your frontends
- [ ] Database volume is persistent (SQLite) or `DATABASE_URL` points at a managed DB
- [ ] Alerts on error rate and p99 latency (queries in `observability.md`)
