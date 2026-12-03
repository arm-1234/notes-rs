# Contributing

## Setup

```sh
brew install rustup protobuf buf grpcurl cargo-deny   # macOS
rustup default stable
cp .env.example .env                                   # optional; defaults work
make check                                             # must pass before every PR
```

## Workflow

- Branch from `main`, keep PRs small and single-purpose.
- `make check` locally; CI runs the same plus `buf breaking`, `cargo deny`, and a Docker image smoke test (build, start, probes, a write, graceful stop).
- Fill in the PR template checklist.

## Adding an RPC

Work outside-in; the compiler tells you what is missing at each step.

1. **Contract** — add the `rpc`, its messages and a `google.api.http` option to
   `proto/notes/v1/notes.proto`. Run `make proto-lint`.
2. **Domain** — add the use case to `crates/biz/src/usecase.rs` with
   `#[instrument]`, validation and unit tests (in-memory repo).
3. **Storage** — extend `NoteRepo` and `SqliteNoteRepo`; add a migration if the
   schema changes; add a repo test.
4. **gRPC** — `cargo build` now fails until you implement the new trait method in
   `crates/service/src/notes.rs`. Map proto ↔ domain in `mapping.rs`.
5. **HTTP** — add a handler in `crates/server/src/http/notes.rs` that calls the
   same trait method, and register the route in `http/mod.rs` exactly as in the
   proto `google.api.http` option.
6. **Tests** — add HTTP and gRPC cases to `crates/server/tests/notes_api.rs`.

## Conventions

| Topic | Rule |
|---|---|
| Errors | Return `BizError`; never build a `tonic::Status` in `biz` or `data`. No `unwrap`/`expect`/`panic!` outside tests (clippy enforces). |
| Logging | Use `tracing` macros with fields: `tracing::warn!(note_id = %id, "…")`. No `println!`. Never log secrets, tokens, bodies or personal data. |
| Spans | `#[instrument(skip_all, fields(...))]` on use cases and repo methods. |
| Metrics | Bounded label values only. Never put IDs, emails or free text in a label. |
| Config | New setting → `config.rs` (with validation and a test) + `.env.example` + `docs/production.md` if operators must set it. |
| Protos | Additive changes only. Never renumber or reuse a field; reserve removed ones. `buf breaking` blocks violations. |
| Migrations | Append-only. Never edit a migration that has been merged. |
| Tests | Arrange / Act / Assert; name tests after the behaviour (`delete_twice_returns_not_found`). |
| Dependencies | Add to `[workspace.dependencies]` in the root `Cargo.toml`, then `.workspace = true` in the crate. `cargo deny` must stay green. |
| Comments | Code should read without them; comment only the non-obvious *why*. |
