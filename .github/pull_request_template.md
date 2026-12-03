## What and why

<!-- One or two sentences: what changes for a caller, and why. -->

## Checklist

- [ ] `make check` passes locally (fmt, clippy, tests)
- [ ] Proto changes are backwards compatible (`buf breaking` is green) or the PR explains the migration
- [ ] New RPC is exposed on **both** gRPC and HTTP, with a test for each
- [ ] New errors map to the right `BizError` / gRPC code; no internal details leak to clients
- [ ] New config is read in `config.rs`, validated, documented in `.env.example`
- [ ] No secrets, tokens or personal data in logs, span fields or metric labels
- [ ] Metric labels are bounded (route templates, not raw IDs)
