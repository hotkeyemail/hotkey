#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
image="otel/opentelemetry-collector:0.166.0@sha256:5dfb40297a8da893e4e9b6b98d3ddbdd9082f73611170d6381e355e08b235334"
agent="Hotkey Email/1.0 (collector)"
token="collector-test-$(openssl rand -hex 16)"
work=$(mktemp -d)
container=""
server=""

cleanup() {
  local status=$?
  if [[ $status -ne 0 ]]; then
    cat "$work/glyphs.log" "$work/collector.log" 2>/dev/null || true
  fi
  [[ -z "$server" ]] || kill "$server" 2>/dev/null || true
  [[ -z "$container" ]] || docker rm --force "$container" >/dev/null
  rm -rf "$work"
  exit "$status"
}
trap cleanup EXIT

fail() {
  echo "collector: $1" >&2
  exit 1
}

wait_for() {
  for _ in $(seq 150); do
    if "$@"; then
      return 0
    fi
    sleep 0.2
  done
  return 1
}

collector_logged() {
  docker logs "$container" >"$work/collector.log" 2>&1
  grep -qF -- "$1" "$work/collector.log"
}

cargo build --manifest-path "$root/Cargo.toml" --package hotkey-glyphs --bin glyphs --locked
binary="${CARGO_TARGET_DIR:-$root/target}/debug/glyphs"

container=$(docker run --detach --publish 127.0.0.1:0:4318 \
  --volume "$root/infra/glyphs/collector.yaml:/etc/otelcol/config.yaml:ro" "$image")
wait_for collector_logged "Everything is ready" || fail "the Collector did not start"
receiver=$(docker port "$container" 4318/tcp)

env -i GLYPHS_BIND=127.0.0.1:0 GLYPHS_OPS_BIND=127.0.0.1:0 GLYPHS_DNS_SERVERS=127.0.0.1 \
  GLYPHS_OTLP_ENDPOINT="http://$receiver" GLYPHS_OTLP_TOKEN="$token" \
  "$binary" 2>"$work/glyphs.log" &
server=$!
wait_for grep -q "listening public=" "$work/glyphs.log" || fail "glyphs did not start"
public="http://$(sed -n 's/.*listening public=\([^ ]*\) .*/\1/p' "$work/glyphs.log")"

status() {
  curl --silent --output /dev/null --max-time 10 --write-out '%{http_code}' "$@"
}

[[ "$(status "$public/v1/gmail.com")" == 403 ]] || fail "expected 403"
[[ "$(status --user-agent "$agent" "$public/v1/gmail.com")" == 404 ]] || fail "expected 404"
[[ "$(status --user-agent "$agent" "$public/v1/127.0.0.1")" == 400 ]] || fail "expected 400"

kill -TERM "$server"
wait "$server" || fail "glyphs did not stop cleanly"
server=""
! grep -qE "metrics export|did not complete" "$work/glyphs.log" || fail "glyphs reported an export problem"

wait_for collector_logged "glyphs.request.duration" || fail "the Collector received no metrics"

expected=$(sed -n '/^## OTLP instruments/,/^## OTLP resource/s/^| `\([^`]*\)`.*/\1/p' \
  "$root/docs/services/glyphs-metrics.md" | sort)
received=$(sed -n 's/.*-> Name: \(.*\)$/\1/p' "$work/collector.log" | sort -u)
[[ -n "$expected" && "$received" == "$expected" ]] ||
  fail "instrument names differ from the contract: $received"
echo "ok: the Collector received exactly the documented instruments"

attributes=$(sed -n '/Resource attributes:/,/ScopeMetrics #0/s/^ *-> \([^:]*\):.*/\1/p' \
  "$work/collector.log" | sort -u | tr '\n' ' ')
[[ "$attributes" == "glyphs.build.commit service.name service.version " ]] ||
  fail "unexpected resource attributes: $attributes"
echo "ok: the resource holds only the documented attributes"

for forbidden in gmail.com "$agent" "$token"; do
  ! grep -qF -- "$forbidden" "$work/collector.log" ||
    fail "the Collector saw request data or the token"
done
echo "collector: passed"
