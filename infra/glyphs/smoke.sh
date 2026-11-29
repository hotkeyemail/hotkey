#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
agent="Hotkey Email/1.0 (smoke)"
commit=$(git -C "$root" rev-parse HEAD)
export GLYPHS_OPS_HOST_PORT="${GLYPHS_OPS_HOST_PORT:-18081}"
export GLYPHS_OPS_TOKEN="smoke-first-$(openssl rand -hex 16)"
export GLYPHS_COMMIT=""
export GLYPHS_CONTACT_URL=""
export GLYPHS_DNS_SERVERS=""
ops="http://127.0.0.1:$GLYPHS_OPS_HOST_PORT"

compose() {
  docker compose --project-name glyphs-smoke --file "$root/infra/glyphs/compose.yaml" "$@"
}

cleanup() {
  local status=$?
  if [[ $status -ne 0 ]]; then
    compose logs --no-color || true
  fi
  compose down --volumes --timeout 10 || true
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
expect "invalid domain" "$(status --user-agent "$agent" "$public/v1/127.0.0.1")" 400
expect "other methods" \
  "$(status --user-agent "$agent" --request POST "$public/v1/gmail.com")" 405
expect "no ops route on the public port" "$(status --user-agent "$agent" "$public/metrics")" 400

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
