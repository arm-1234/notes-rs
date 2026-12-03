# Architecture

## Layers

```
            ┌──────────────────────── crates/server ────────────────────────┐
 request ─► │ middleware → router ─┬─► http/  (axum handlers) ─┐            │
            │                      └─► grpc   (tonic Routes)  ─┤            │
            └──────────────────────────────────────────────────┼────────────┘
                                                               ▼
                       crates/service   NoteService: implements generated NotesService trait
                                                               ▼
                       crates/biz       NoteUsecase: rules + validation, NoteRepo trait
                                                               ▲
                       crates/data      SqliteNoteRepo: implements NoteRepo with sqlx
```

| Crate | Owns | Must not know about |
|---|---|---|
| `api` | Generated proto types, gRPC client/server, JSON mapping | Anything hand-written |
| `biz` | Domain types, invariants, use cases, `NoteRepo` trait, `BizError` | Protobuf, HTTP, gRPC, SQL |
| `data` | SQL, migrations, row ↔ domain mapping | Protobuf, HTTP, gRPC |
| `service` | Proto ↔ domain mapping, `BizError` → `tonic::Status` | HTTP, SQL |
| `server` | Config, telemetry, middleware, transports, process lifecycle | Business rules |

The compiler enforces most of this: `biz` has no dependency on `api`, `tonic`,
`axum` or `sqlx`, so it cannot import them.

## One port, two protocols

`server/src/router.rs` routes by `content-type`:

- `application/grpc*` → tonic `Routes` (NotesService, grpc.health.v1, reflection)
- anything else → axum REST routes in `server/src/http/`

REST handlers decode JSON into the **generated proto request types** and call the
**same** `NotesService` trait methods gRPC uses. There is one implementation per
RPC; HTTP is a thin transcoding layer, like grpc-gateway or Kratos'
`protoc-gen-go-http`.

## Middleware order

Outermost first (`server/src/app.rs`):

1. **request_context** — request ID, tracing span (joins incoming W3C
   `traceparent`), access log, RED metrics. Wraps everything so even panics and
   timeouts are logged and counted.
2. **catch_panic** — a panicking handler becomes a 500 error instead of a dropped
   connection.
3. **timeout** — `REQUEST_TIMEOUT_SECS`; HTTP gets 504, gRPC gets `DEADLINE_EXCEEDED`.
4. HTTP only: body limit (`MAX_REQUEST_BYTES`), gzip compression, CORS.
   gRPC only: max message size (same limit).

## Errors

```
BizError (biz)  ──to_status()──►  tonic::Status (service)  ──ApiError──►  HTTP status + JSON (server/http)
```

| BizError | gRPC | HTTP |
|---|---|---|
| `InvalidArgument(msg)` | `INVALID_ARGUMENT` | 400 |
| `NotFound(id)` | `NOT_FOUND` | 404 |
| `Storage(source)` | `INTERNAL` ("internal error") | 500 |

`Storage` errors are logged with their source inside the request span and never
sent to clients. HTTP errors use the Google API error shape:

```json
{ "error": { "code": 404, "status": "NOT_FOUND", "message": "note … not found" } }
```

## Data conventions

- IDs are UUIDv7 (time-ordered). List endpoints page with a keyset cursor on
  `id`; `next_page_token` is opaque to clients and empty on the last page.
- Timestamps are stored and returned in UTC with millisecond precision.
- JSON follows the proto3 JSON mapping (camelCase, RFC 3339 timestamps, default
  values omitted).
- Migrations live in `crates/data/migrations/` and run at startup. Never edit a
  migration that has shipped; add a new one.

## Lifecycle

```
SIGTERM ─► readiness withdrawn (/readyz 503, gRPC health NOT_SERVING)
        ─► stop accepting connections, drain in-flight requests
        ─► after SHUTDOWN_TIMEOUT_SECS, abandon what is left
        ─► close DB pool ─► flush traces ─► exit
```
