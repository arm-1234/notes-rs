# syntax=docker/dockerfile:1.7

FROM rust:1-bookworm AS builder
RUN apt-get update \
    && apt-get install -y --no-install-recommends protobuf-compiler \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/app/target \
    cargo build --release --locked -p notes-server \
    && cp target/release/notes-server /usr/local/bin/notes-server
RUN mkdir -p /out/data

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=builder /usr/local/bin/notes-server /usr/local/bin/notes-server
COPY --from=builder --chown=65532:65532 /out/data /data
WORKDIR /data
ENV HOST=0.0.0.0 \
    PORT=8080 \
    ADMIN_PORT=9090 \
    DATABASE_URL=sqlite:///data/notes.db \
    LOG_FORMAT=json
EXPOSE 8080 9090
USER nonroot:nonroot
ENTRYPOINT ["/usr/local/bin/notes-server"]
