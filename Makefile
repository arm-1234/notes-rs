ADDR ?= localhost:8080
ADMIN ?= localhost:9090

.PHONY: run build test lint fmt check proto-lint deny docker up down metrics grpc-list grpc-create http-create http-list

run:
	LOG_FORMAT=pretty cargo run -p notes-server

build:
	cargo build --release --locked -p notes-server

test:
	cargo test --workspace

lint:
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets -- -D warnings

fmt:
	cargo fmt --all

proto-lint:
	buf lint
	buf build -o /dev/null

deny:
	cargo deny check advisories licenses bans sources

check: proto-lint lint test

docker:
	docker build -t notes-server:local .

up:
	docker compose up --build

down:
	docker compose down

metrics:
	curl -s http://$(ADMIN)/metrics | grep -E '^server_'

grpc-list:
	grpcurl -plaintext $(ADDR) list
	grpcurl -plaintext -d '{"page_size": 10}' $(ADDR) notes.v1.NotesService/ListNotes

grpc-create:
	grpcurl -plaintext -d '{"title": "from grpcurl", "body": "hello"}' $(ADDR) notes.v1.NotesService/CreateNote

http-create:
	curl -s -X POST http://$(ADDR)/v1/notes -H 'content-type: application/json' -d '{"title": "from curl", "body": "hello"}'

http-list:
	curl -s 'http://$(ADDR)/v1/notes?pageSize=10'
