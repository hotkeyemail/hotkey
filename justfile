# Optional shortcuts; Bun and Cargo commands work without Just installed.
default:
    @just --list

install:
    bun install --frozen-lockfile

build:
    bun run build

check:
    bun run check

fmt:
    bun run fmt

verify:
    bun run verify

dev:
    bun run dev
