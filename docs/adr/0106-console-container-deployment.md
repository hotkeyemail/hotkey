# Console container deployment

Date: 2026-12-01

The user asked for console CI, HTTPS ingest and a Dockerfile.

- **Image.** The user approved `oven/bun:1.2.20-slim`, pinned by digest, to build and run
  the console (see the
  [record](../dependency-records.md#console-container-image--2026-12-01)).
- **HTTPS ingest.** The deployment's existing reverse proxy, Dokploy's Traefik, terminates
  TLS in front of `vmauth`. No proxy is added.
- **Access.** The console stays private: loopback publishing, reached by SSH tunnel or a
  private proxy. Host port 3100 avoids Dokploy's dashboard on 3000.
- **Listener.** `CONSOLE_HOST` sets the listen address. It defaults to loopback, and only
  the image widens it.
- **Migrations.** The container migrates the auth database before each start, so a
  deployment needs no separate step. A `CONSOLE_DB` that points nowhere therefore starts
  with no accounts instead of failing.
- **React mode.** The server runs without `NODE_ENV=production`, as `bun run start`
  does, so it renders with React's development build. Bun 1.2.20 cannot load the
  production server renderer of React 19.3.1; the container smoke test found this.
  The browser bundle is still a production build. Revisit when the Bun pin is upgraded.
- **Networks.** Dokploy 0.30.0 deprecates Isolated Deployments. Its source adds the shared
  network only to a service with a domain, so the deployment keeps the default settings and
  only `vmauth` joins it. The metrics store is addressed as `console-metrics`, because a
  `metrics` service of another application on the shared network could otherwise answer to
  that name. Not verified on a live server.

This is configuration, not production acceptance.
