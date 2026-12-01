#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
project="console-smoke-$$"
export CONSOLE_URL="http://localhost:3000"
export CONSOLE_HOST_PORT=0
export CONSOLE_DB=""
export CONSOLE_PROXY_IP_HEADER=""
export CONSOLE_SECRET="$(openssl rand -hex 32)"
export CONSOLE_INGEST_TOKEN="$(openssl rand -hex 32)"
export CONSOLE_INITIAL_PASSWORD="$(openssl rand -hex 16)"
email="smoke@example.com"
scratch=$(mktemp -d)
url=""

compose() {
  docker compose --project-name "$project" --file "$root/infra/console/compose.deploy.yaml" "$@"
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
  rm -rf "$scratch"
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

start() {
  compose up --detach --wait --wait-timeout 180 "$@"
  url="http://$(compose port console 3000)"
}

inspect() {
  docker inspect --format "$2" "$(compose ps --quiet "$1")"
}

sign_in() {
  status --header "Origin: $CONSOLE_URL" --header "Content-Type: application/json" \
    --data "{\"email\":\"$email\",\"password\":\"$1\"}" "$url/api/auth/sign-in/email"
}

manage() {
  compose exec -T -e CONSOLE_INITIAL_PASSWORD console bun src/auth/manage.ts "$@"
}

published() {
  inspect "$1" '{{range $port, $bindings := .NetworkSettings.Ports}}{{range $bindings}}{{$port}}={{.HostIp}} {{end}}{{end}}'
}

start --build
expect "console page" "$(status "$url/")" 200
page=$(curl --silent --fail --max-time 10 "$url/")
[[ "$page" == *'type="password"'* ]] || fail "the sign-in form did not render"
echo "ok: the sign-in form renders"
expect "signed-out service page redirects" "$(status "$url/services/glyphs")" 307

manage bootstrap "$email" Smoke
if manage bootstrap second@example.com Second; then
  fail "a second administrator was created"
fi
echo "ok: only one administrator can be bootstrapped"
expect "sign in" "$(sign_in "$CONSOLE_INITIAL_PASSWORD")" 200
expect "wrong password" "$(sign_in wrong-password-123456789)" 401

expect "console published on loopback only" "$(published console)" "3000/tcp=127.0.0.1 "
expect "metrics publish no port" "$(published metrics)" ""
expect "ingest publishes no port" "$(published ingest)" ""
expect "non-root user" "$(inspect console '{{.Config.User}}')" "bun"
expect "read-only root" "$(inspect console '{{.HostConfig.ReadonlyRootfs}}')" "true"
expect "dropped capabilities" "$(inspect console '{{json .HostConfig.CapDrop}}')" '["ALL"]'

ingest="http://$(inspect ingest '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}'):8427"
otlp="$ingest/opentelemetry/v1/metrics"
export_status() {
  status --header "Content-Type: application/x-protobuf" --data-binary "" "$@"
}
curl --silent --output /dev/null --retry 30 --retry-delay 1 --retry-all-errors "$otlp"
expect "export without a token" "$(export_status "$otlp")" 401
expect "export with a wrong token" \
  "$(export_status --header "Authorization: Bearer wrong-$CONSOLE_INGEST_TOKEN" "$otlp")" 401
expect "export with the token" \
  "$(export_status --header "Authorization: Bearer $CONSOLE_INGEST_TOKEN" "$otlp")" 200
refused=$(status --header "Authorization: Bearer $CONSOLE_INGEST_TOKEN" "$ingest/api/v1/query?query=up")
[[ "$refused" == 4* ]] || fail "ingest answered a query with $refused"
echo "ok: ingest refuses queries"
compose exec -T console bun -e \
  'const r = await fetch(new URL("/api/v1/query?query=up", process.env.CONSOLE_METRICS_URL)); process.exit(r.ok ? 0 : 1)'
echo "ok: the console reaches the metrics store"

start --force-recreate
expect "account survives recreation" "$(sign_in "$CONSOLE_INITIAL_PASSWORD")" 200

snapshot="/data/backup-smoke.sqlite"
compose exec -T console bun -e \
  'const { Database } = require("bun:sqlite"); new Database(process.env.CONSOLE_DB, { readonly: true }).run("VACUUM INTO ?", [process.argv[1]])' \
  "$snapshot"
docker cp "$(compose ps --quiet console):$snapshot" "$scratch/console.sqlite"
compose exec -T console rm -f "$snapshot"
test -s "$scratch/console.sqlite"
echo "ok: backup copied out of the container"

container=$(compose ps --quiet console)
image=$(docker inspect --format '{{.Image}}' "$container")
compose stop console
docker run --rm --user root --volumes-from "$container" --volume "$scratch:/restore:ro" "$image" sh -c '
  install -d -m 700 -o bun -g bun /data/restore-smoke &&
    install -m 600 -o bun -g bun /restore/console.sqlite /data/restore-smoke/console.sqlite'
restored=$(docker run --rm --volumes-from "$container" "$image" bun -e \
  'const { Database } = require("bun:sqlite"); const db = new Database("/data/restore-smoke/console.sqlite", { readwrite: true }); db.transaction(() => { db.run("DELETE FROM session"); db.run("DELETE FROM verification"); })(); console.log(db.query("SELECT count(*) AS total FROM user").get().total)')
expect "restored account count" "$restored" 1
export CONSOLE_DB=/data/restore-smoke/console.sqlite
start
expect "restored account signs in" "$(sign_in "$CONSOLE_INITIAL_PASSWORD")" 200

logs=$(compose logs --no-color)
for forbidden in "$CONSOLE_SECRET" "$CONSOLE_INGEST_TOKEN" "$CONSOLE_INITIAL_PASSWORD" "$email"; do
  [[ "$logs" != *"$forbidden"* ]] || fail "logs contain a secret or an account address"
done
echo "ok: logs hold no secret or account address"
