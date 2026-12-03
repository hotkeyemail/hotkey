FROM oven/bun:1.2.20-slim@sha256:7973404796c472ffeb7c4d7a7790db116eaa8cafa0160473dbb03820e7a95b8c AS base
WORKDIR /app

FROM base AS manifests
COPY package.json bun.lock ./
COPY apps/desktop/package.json apps/desktop/
COPY apps/www/package.json apps/www/
COPY infra/console/package.json infra/console/
COPY infra/status/package.json infra/status/
COPY packages/ui/package.json packages/ui/

FROM manifests AS build
RUN bun install --frozen-lockfile --filter @hotkey/console
COPY packages/ui packages/ui
COPY infra/console infra/console
RUN cd infra/console && bun --bun run build

FROM manifests AS runtime
RUN bun install --frozen-lockfile --production --filter @hotkey/console \
    && install -d -m 700 -o bun -g bun /data
COPY --from=build /app/infra/console/dist infra/console/dist
COPY infra/console/server.mjs infra/console/
COPY infra/console/drizzle infra/console/drizzle
COPY infra/console/src/auth infra/console/src/auth
WORKDIR /app/infra/console
ENV CONSOLE_HOST=0.0.0.0 CONSOLE_PORT=3000 CONSOLE_DB=/data/console.sqlite
USER bun
CMD ["sh", "-c", "bun src/auth/manage.ts migrate && exec bun server.mjs"]
