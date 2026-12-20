# PBai_backEnd: the Go API server. The frontend lives in its own repository
# (PBai_front) and talks to this server only through contracts/openapi.json.
# GNU make 3.81 compatible (macOS default).

-include .env
export

VERSION := $(shell git rev-parse --short HEAD 2>/dev/null || echo dev)
GENERATED := contracts internal/storage/sqlite/dbgen

.PHONY: setup generate dev test build verify

setup: ## download Go modules
	go mod download

generate: ## sqlc code and the OpenAPI contract
	sqlc generate
	go run ./cmd/pbai-openapi > contracts/openapi.json

dev: ## run the server (MOCK by default) on 127.0.0.1:8780
	@test -n "$$PBAI_API_TOKEN" || { echo "set PBAI_API_TOKEN (in .env or the environment)"; exit 1; }
	go run -ldflags "-X main.version=$(VERSION)" ./cmd/pbai-server

test: ## vet and race-enabled tests
	go vet ./...
	go test -race ./...

build: ## bin/pbai-server
	go build -ldflags "-X main.version=$(VERSION)" -o bin/pbai-server ./cmd/pbai-server

verify: generate ## generated files unchanged, then test and build
	@test -z "$$(git status --porcelain -- $(GENERATED))" || { git status --short -- $(GENERATED); echo "generated files differ: run make generate and commit"; exit 1; }
	$(MAKE) test build
