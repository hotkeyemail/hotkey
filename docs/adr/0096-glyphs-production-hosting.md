# Glyphs production hosting

Date: 2026-11-29

The user chose to host Glyphs at `https://glyphs.hotkey.email` on their own VPS with
Dokploy, replacing the `glyphs.fly.dev` prototype. The Fly.io configuration is removed.

- **Deployment unit.** A Docker Compose file in `apps/glyphs`, with a health check,
  resource limits and a read-only, unprivileged container.
- **Proxy.** DNS points straight at the VPS and Dokploy's Traefik terminates TLS. The
  client address for rate limiting comes from `X-Forwarded-For`.
- **Operations.** The ops listener is published only on the VPS loopback interface and
  still requires its token; the dashboard is reached through an SSH tunnel.
- **Desktop default.** The desktop client asks the new domain.

This is configuration, not production acceptance. The deployment, the live domain and the
image build remain to be verified.
