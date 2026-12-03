# notes-rs

Reference Rust service that serves **gRPC and HTTP/JSON on one port** from one
proto definition, with structured logs, distributed tracing, Prometheus metrics,
health probes and graceful shutdown built in.

Stack: **tonic + prost + axum + sqlx + tracing + OpenTelemetry** — the same
combination used in production by Datadog (Vector), Materialize, GreptimeDB,
Restate, Mysten Labs and others.

To start a new service from this template, see
[Create a new project from this template](#create-a-new-project-from-this-template).

## Quick start

```sh
make run          # API on :8080 (gRPC + HTTP), metrics on :9090
make check        # proto lint + fmt + clippy + tests — what CI runs
make up           # docker compose: service + Jaeger UI on http://localhost:16686
```

Needs Rust stable and `protoc`. Optional: `grpcurl`, `buf`, `cargo-deny`, Docker.

```sh
curl -s -X POST localhost:8080/v1/notes -H 'content-type: application/json' -d '{"title":"hi"}'
grpcurl -plaintext localhost:8080 list
curl -s localhost:9090/metrics | grep ^server_
```

## Documentation

| Doc | Read it when |
|---|---|
| [docs/architecture.md](docs/architecture.md) | You want to know where code goes and how a request flows |
| [docs/observability.md](docs/observability.md) | You are debugging, adding logs/spans/metrics, or wiring dashboards |
| [docs/production.md](docs/production.md) | You are deploying, or deciding what still needs adding |
| [CONTRIBUTING.md](CONTRIBUTING.md) | You are opening a PR or adding an RPC |
| [.env.example](.env.example) | You need a config value |

## Layout

```text
proto/notes/v1/notes.proto   API contract (messages, RPCs, HTTP routes)
crates/
  api/       generated code (prost, tonic, pbjson)
  biz/       domain types, rules, use cases, repository trait
  data/      sqlx repository + migrations
  service/   gRPC trait implementation, proto ↔ domain
  server/    config, telemetry, middleware, HTTP routes, gRPC wiring, main
scripts/new-project.sh       scaffold a new service from this template
```

## Create a new project from this template

The word `notes` is used in two ways here:

- **Project prefix:** crate names (`notes-api` … `notes-server`), the binary, the
  Docker image, `SERVICE_NAME`, and the SQLite file. The script renames these.
- **Example domain:** `Note`, `NoteRepo`, `NotesService`, `proto/notes/v1`. You
  replace these with your own entity by hand (step 3), using `Note` as a working
  model.

### 1. Install the tools (once per machine)

```sh
brew install rustup protobuf buf grpcurl cargo-deny   # macOS
rustup default stable
```

On Linux, install `protobuf-compiler` from your package manager and `rustup`
from https://rustup.rs.

### 2. Generate the project

Run this from inside this repository:

```sh
scripts/new-project.sh orders                # creates ../orders-rs
scripts/new-project.sh orders ~/code/orders  # or choose the destination
```

The name must be lowercase letters and digits, starting with a letter. The script:

- copies the repository, leaving out `target/`, `.git/`, `.env`, local databases
  and the script itself;
- renames `notes-api`, `notes_api`, … `notes-server`, `notes-rs` and `notes.db`
  to `orders-…`;
- deletes `Cargo.lock`, so the next build resolves current versions.

Then:

```sh
cd ../orders-rs
git init && git add -A && git commit -m "chore: scaffold from notes-rs template"
make check   # proto lint + fmt + clippy + all tests; must be green before you change anything
make run     # http://localhost:8080 (gRPC + HTTP), metrics on :9090
```

The project now builds and passes its tests, but it still serves the `Note`
example API.

### 3. Replace the example domain with yours

Work outside-in. After each step, `cargo build` tells you what is still
missing. The example below adds `Order`; use your own entity name.

| Step | Copy from | Create | Change |
|---|---|---|---|
| Contract | `proto/notes/v1/notes.proto` | `proto/orders/v1/orders.proto` | package `orders.v1`, messages, RPCs, `google.api.http` routes. Run `make proto-lint`. |
| Codegen | `crates/api/build.rs`, `src/lib.rs` | — | point the proto path, `include_proto!("orders.v1")`, the serde include and the pbjson prefix `".orders"` at the new package |
| Domain | `crates/biz/src/{note,repo,usecase}.rs` | `order.rs` and an order use case | your types, validation rules and limits, plus unit tests with the in-memory repo |
| Storage | `crates/data/src/note_repo.rs` and its migration | `order_repo.rs` and a new `migrations/<timestamp>_create_orders.sql` | SQL and the row ↔ domain mapping; add a repo test |
| gRPC | `crates/service/src/{notes,mapping}.rs` | `orders.rs` | implement the generated `OrdersService` trait; map proto ↔ domain |
| HTTP | `crates/server/src/http/notes.rs` | `http/orders.rs` | handlers call the same trait methods; register routes in `http/mod.rs` exactly as in the proto |
| Wiring | `crates/server/src/{app,grpc,lifecycle}.rs` | — | build the new repo → use case → service; add it to gRPC routes, reflection and health |
| Tests | `crates/server/tests/notes_api.rs` | `orders_api.rs` | CRUD over both HTTP and gRPC; update `NOTES_SERVICE` in `tests/common/mod.rs` |

Once your entity works end to end, delete every `note*` file, the notes
migration and `proto/notes/`, then:

```sh
grep -rni note --exclude-dir=target .   # should print nothing
make check
```

Leave everything under `server/src/telemetry`, `server/src/middleware`,
`admin.rs`, `config.rs` and `http/{error,health}.rs` as it is. That is the
platform layer: logs, traces, metrics, request IDs, timeouts, health probes and
shutdown. Every service gets it unchanged.

### 4. Before the first deploy

Go through the checklist in [docs/production.md](docs/production.md). It lists
what this template deliberately leaves to each project: authentication,
Postgres, rate limiting, TLS, secrets and so on.
