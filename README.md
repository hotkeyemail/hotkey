<img src="assets/icon.svg" width="64" height="64" alt="">

# hotkey

**The email client for what's next.**

Hotkey is a planned keyboard-driven, offline-first desktop email client for technical people. It starts on macOS, with a provider-independent Rust engine and future desktop platforms in mind.

The initial Tauri desktop scaffold uses React/TypeScript with Vite and an independent Rust engine. It displays temporary synthetic mail across two accounts with generated Rust-to-TypeScript bindings. Real provider integration, persistence and remaining framework acceptance checks are still ahead. No release date is committed.

- [Project specification](docs/project-spec.md)
- [Milestones and backlog](docs/roadmap.md)
- [Decisions and open questions](docs/decisions.md)
- [Agent working rules](AGENTS.md)
- [Development setup and commands](docs/development.md)

With the tool versions listed in the development guide:

```sh
bun install --frozen-lockfile
bun run verify
bun run dev
```

The default development command opens the Tauri desktop scaffold. See [desktop instructions](apps/desktop/README.md) for its scope and commands.

The goal is a fully open-source application with no mandatory hosted infrastructure beyond the user's email provider. The application license is pending dependency review; no license grant is implied until a license is added.
