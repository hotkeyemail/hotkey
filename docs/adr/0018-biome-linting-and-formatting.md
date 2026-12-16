# Biome linting and formatting

Date: 2026-11-17

The user approved exact root development dependency `@biomejs/biome@2.6.8`.
Biome owns supported JS/TS/JSX/TSX, JSON/JSONC and CSS formatting and linting
across the project through root `biome.json`. Recommended rules
are augmented with explicit errors for `any`, non-null assertions, loose equality,
console calls, unused imports/variables, type imports and unsafe HTML injection.
Warnings fail the root lint command; import organization is required.
Generated outputs/build directories and content fixtures retain their owning tools.
Rust continues to use rustfmt/Clippy and TypeScript retains compiler checks.

Assessment: existing tools did not provide frontend linting/formatting. Biome
2.6.8 is actively maintained upstream (https://github.com/biomejs/biome), dual
MIT OR Apache-2.0, compatible with the project's open-source direction; final
application redistribution review remains separate. It runs locally without an
account or service and adds no application runtime dependency. Installation
resolves version-matched optional platform binaries; the installed graph adds
Biome and the host binary. The binary is executable development tooling and
must be updated through the dependency approval policy. ESLint plus Prettier
would require more dependencies/configuration; retaining only tsc leaves the
requested lint/format gap. Adoption verification includes a zero-warning Biome
check, existing workspace checks and deterministic frontend tests.
