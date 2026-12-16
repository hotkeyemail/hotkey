# Rust dependency scanning

Date: 2026-11-29

The user approved cargo-audit 0.23.0 (Apache-2.0 or MIT, `rustsec/rustsec`) to check the
workspace `Cargo.lock` against the RustSec advisory database. The
[workflow](../../.github/workflows/audit.yml) builds it from crates.io with its locked graph,
on lockfile changes and daily, with read-only repository access and no secrets. It is not
linked into any Hotkey build. Building it costs CI minutes, and each run downloads the
advisory database.

- **Its own dependencies.** On this date its published lockfile had four vulnerabilities,
  in `quinn-proto` (two), `quinn-udp` and `url`, and ten warnings. The user accepted this
  for the CI-only scope.
- **Updates.** `url` moved to 2.5.9 (with `form_urlencoded` 1.2.3) for RUSTSEC-2026-0592
  and `cookie` to 0.18.3 for RUSTSEC-2026-0594.
- **Ignored.** [`.cargo/audit.toml`](../../.cargo/audit.toml) ignores only RUSTSEC-2026-0459
  (CVE-2026-119375). The bundled SQLite 3.51.3 in `libsqlite3-sys` 0.37.0 **is still
  affected**: it can expose process memory when it opens a crafted database and
  write-ahead-log pair that a less trusted party could have written. The fix needs
  `libsqlite3-sys` 0.39.0 or later, which `sqlx-sqlite` 0.9.0 does not allow and 0.9.1
  does. That upgrade needs its own approval. Remove the entry with it.
- **Limits.** Unmaintained and unsound warnings do not fail the job. Debian packages in the
  Glyphs image, base images and JavaScript packages are not scanned.
- **Alternatives.** cargo-deny, osv-scanner and Dependabot alerts were not chosen.
