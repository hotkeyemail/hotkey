#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
agent="Hotkey Email/1.0 (smoke)"
commit=$(git -C "$root" rev-parse HEAD)
project="glyphs-smoke-$$"
export GLYPHS_OPS_HOST_PORT="${GLYPHS_OPS_HOST_PORT:-0}"
export GLYPHS_OPS_TOKEN="smoke-first-$(openssl rand -hex 16)"
export GLYPHS_COMMIT=""
export GLYPHS_CONTACT_URL=""
export GLYPHS_DNS_SERVERS=""
export GLYPHS_OTLP_ENDPOINT=""
export GLYPHS_OTLP_TOKEN=""
export GLYPHS_RATE_PER_MINUTE="90"
export GLYPHS_MAX_CONCURRENT_LOOKUPS="16"
ops=""

compose() {
  docker compose --project-name "$project" --file "$root/infra/glyphs/compose.yaml" "$@"
}

cleanup() {
  local status=$?
  if [[ $status -ne 0 ]]; then
    compose logs --no-color || true
  fi
  if ! compose down --volumes --rmi local --timeout 10; then
    echo "smoke: cleanup failed; remove the Compose project $project" >&2
    status=1
  fi
  exit "$status"
}
trap cleanup EXIT

fail() {
  echo "smoke: $1" >&2
  exit 1
}

expect() {
  [[ "$2" == "$3" ]] || fail "$1: expected '$3', got '$2'"
  echo "ok: $1"
}

status() {
  curl --silent --output /dev/null --max-time 10 --write-out '%{http_code}' "$@"
}

metrics_status() {
  status --header "Authorization: Bearer $1" "$ops/metrics"
}

start() {
  compose up --detach --wait --wait-timeout 120 "$@"
  ops="http://$(compose port glyphs 8081)"
}

inspect() {
  docker inspect --format "$1" "$(compose ps --quiet glyphs)"
}

start --build
expect "health" "$(status "$ops/healthz")" 200
expect "metrics without a token" "$(status "$ops/metrics")" 401
expect "metrics with the token" "$(metrics_status "$GLYPHS_OPS_TOKEN")" 200

metrics=$(curl --silent --fail --max-time 10 \
  --header "Authorization: Bearer $GLYPHS_OPS_TOKEN" "$ops/metrics")
[[ "$metrics" == *"\"commit\":\"$commit\""* ]] || fail "metrics do not name commit $commit"
echo "ok: metrics name the built commit"
version=$(compose exec -T glyphs glyphs --version)
[[ "$version" == "glyphs "*" $commit" ]] || fail "unexpected version output: $version"
echo "ok: the binary reports $version"

address=$(inspect '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}')
public="http://$address:8080"
expect "missing client agent" "$(status "$public/v1/gmail.com")" 403
expect "mailbox provider without a lookup" \
  "$(status --user-agent "$agent" "$public/v1/gmail.com")" 404
expect "public health without a client agent" "$(status "$public/healthz")" 200
expect "invalid domain" "$(status --user-agent "$agent" "$public/v1/127.0.0.1")" 400
expect "other methods" \
  "$(status --user-agent "$agent" --request POST "$public/v1/gmail.com")" 405
expect "no ops route on the public port" "$(status --user-agent "$agent" "$public/metrics")" 400

expect "rate limit setting reaches the server" \
  "$(compose exec -T glyphs printenv GLYPHS_RATE_PER_MINUTE)" "90"
expect "lookup budget setting reaches the server" \
  "$(compose exec -T glyphs printenv GLYPHS_MAX_CONCURRENT_LOOKUPS)" "16"

expect "published ports" \
  "$(inspect '{{range $port, $bindings := .NetworkSettings.Ports}}{{range $bindings}}{{$port}}={{.HostIp}} {{end}}{{end}}')" \
  "8081/tcp=127.0.0.1 "
expect "non-root user" "$(inspect '{{.Config.User}}')" "65532:65532"
expect "read-only root" "$(inspect '{{.HostConfig.ReadonlyRootfs}}')" "true"
expect "dropped capabilities" "$(inspect '{{json .HostConfig.CapDrop}}')" '["ALL"]'
expect "no new privileges" "$(inspect '{{json .HostConfig.SecurityOpt}}')" '["no-new-privileges:true"]'
expect "memory limit" "$(inspect '{{.HostConfig.Memory}}')" "1073741824"
expect "cpu limit" "$(inspect '{{.HostConfig.NanoCpus}}')" "1000000000"
expect "restart policy" "$(inspect '{{.HostConfig.RestartPolicy.Name}}')" "unless-stopped"

logs=$(compose logs --no-color)
for forbidden in gmail.com 127.0.0.1/v1 "$GLYPHS_OPS_TOKEN"; do
  [[ "$logs" != *"$forbidden"* ]] || fail "logs contain request data or the token"
done
echo "ok: logs hold no requested domain or token"

sudo kill -KILL "$(inspect '{{.State.Pid}}')"
for _ in $(seq 60); do
  if [[ "$(inspect '{{.RestartCount}} {{.State.Health.Status}}')" == "1 healthy" ]]; then
    break
  fi
  sleep 2
done
expect "restart after a crash" "$(inspect '{{.RestartCount}} {{.State.Health.Status}}')" "1 healthy"

previous=$GLYPHS_OPS_TOKEN
export GLYPHS_OPS_TOKEN="smoke-second-$(openssl rand -hex 16)"
start
expect "old token after rotation" "$(metrics_status "$previous")" 401
expect "new token after rotation" "$(metrics_status "$GLYPHS_OPS_TOKEN")" 200
echo "smoke: passed for commit $commit"
