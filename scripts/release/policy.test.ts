import { expect, test } from "bun:test";
import {
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { bumpFromCommits, bumpVersion } from "./bump";
import { checkVersions } from "./check";
import { eligible, nextVersion, parseVersion, promote } from "./policy";

const sourceCommit = "a".repeat(40);
test("patch for fixes, minor for features and breaking changes, no suffixes or major", () => {
  expect(nextVersion("0.1.0", "fix")).toBe("0.1.1");
  expect(nextVersion("0.1.26", "feature")).toBe("0.2.0");
  expect(nextVersion("0.2.0", "fix")).toBe("0.2.1");
  expect(nextVersion("0.1.9", "breaking")).toBe("0.2.0");
  for (const version of ["01.1.0", "0.1.0-nightly.1", "0.1.0+build", "0.1.9007199254740992"]) {
    expect(() => parseVersion(version)).toThrow();
  }
  expect(() => nextVersion("1.0.0", "fix")).toThrow("M3 policy change");
});
test("72 hours since success, failure retries, manual and docs-only", () => {
  const input = {
    now: "2026-11-22T00:00:00Z",
    lastSuccessfulNightly: "2026-11-19T00:00:00Z",
    changedPaths: ["Cargo.lock"],
    manual: false,
  };
  expect(eligible(input)).toBe(true);
  expect(eligible({ ...input, now: "2026-11-21T23:59:59Z" })).toBe(false);
  expect(eligible({ ...input, changedPaths: ["docs/releasing.md", "README.md"] })).toBe(false);
  expect(eligible({ ...input, changedPaths: ["packages/ui/README.md"] })).toBe(false);
  expect(eligible({ ...input, changedPaths: ["apps/desktop/docs/guide.txt"] })).toBe(false);
  expect(eligible({ ...input, changedPaths: ["packages/ui/README.md", "Cargo.lock"] })).toBe(true);
  expect(eligible({ ...input, changedPaths: [], manual: true })).toBe(true);
  expect(eligible(input)).toBe(true); // Failed attempts never replace last success.
  expect(() => eligible({ ...input, now: "invalid" })).toThrow();
});
function copyWorkspace(): string {
  const root = mkdtempSync(join(tmpdir(), "hotkey-version-"));
  cpSync(join(import.meta.dir, "../../Cargo.lock"), join(root, "Cargo.lock"));
  for (const path of ["crates", "apps", "infra", "packages"]) {
    cpSync(join(import.meta.dir, "../..", path), join(root, path), {
      recursive: true,
      filter: (source) =>
        !source.includes("node_modules") &&
        !source.includes("/target") &&
        !source.includes("/dist"),
    });
  }
  for (const path of ["package.json", "bun.lock", "Cargo.toml", "CHANGELOG.md"]) {
    cpSync(join(import.meta.dir, "../..", path), join(root, path));
  }
  return root;
}

test("workspace check detects real manifest drift", () => {
  checkVersions(join(import.meta.dir, "../.."));
  const root = copyWorkspace();
  try {
    const manifest = join(root, "packages/ui/package.json");
    const original = readFileSync(manifest, "utf8");
    const version = JSON.parse(original).version as string;
    const driftedVersion = `${version.split(".")[0]}.${version.split(".")[1]}.${Number(version.split(".")[2]) + 1}`;
    writeFileSync(
      manifest,
      original.replace(JSON.stringify(version), JSON.stringify(driftedVersion)),
    );
    expect(() => checkVersions(root)).toThrow("version drift");
    writeFileSync(manifest, original);
    const lock = readFileSync(join(root, "Cargo.lock"), "utf8");
    writeFileSync(
      join(root, "Cargo.lock"),
      lock.replace(
        `name = "hotkey-engine"\nversion = "${version}"`,
        `name = "hotkey-engine"\nversion = "${driftedVersion}"`,
      ),
    );
    expect(() => checkVersions(root)).toThrow("Cargo.lock version drift");
    const cargo = readFileSync(join(import.meta.dir, "../../Cargo.toml"), "utf8");
    writeFileSync(
      join(root, "Cargo.toml"),
      cargo.replace(`version = "${version}"`, `version = "${version}-nightly.1"`),
    );
    expect(() => checkVersions(root)).toThrow("plain MAJOR.MINOR.PATCH");
  } finally {
    rmSync(root, { recursive: true });
  }
});

test("bump moves every version location together and stays consistent", () => {
  const root = copyWorkspace();
  try {
    const current = Bun.TOML.parse(readFileSync(join(root, "Cargo.toml"), "utf8")) as {
      workspace: { package: { version: string } };
    };
    const [major, minor, patch] = parseVersion(current.workspace.package.version);
    expect(bumpVersion(root, "fix")).toBe(`${major}.${minor}.${patch + 1}`);
    checkVersions(root);
    expect(bumpVersion(root, "feature")).toBe(`${major}.${minor + 1}.0`);
    checkVersions(root);
    const tauri = join(root, "apps/desktop/src-tauri/tauri.conf.json");
    writeFileSync(
      tauri,
      readFileSync(tauri, "utf8").replace(
        /^\{/,
        `{\n  "injected": { "nested": { "version": "${major}.${minor + 1}.0" } },\n  "version": "${major}.${minor + 1}.0",`,
      ),
    );
    expect(bumpVersion(root, "fix")).toBe(`${major}.${minor + 1}.1`);
    const bumped = JSON.parse(readFileSync(tauri, "utf8"));
    expect(bumped.version).toBe(`${major}.${minor + 1}.1`);
    expect(bumped.injected.nested.version).toBe(`${major}.${minor + 1}.0`);

    const cargoToml = readFileSync(join(root, "Cargo.toml"), "utf8");
    const manifest = join(root, "packages/ui/package.json");
    writeFileSync(
      manifest,
      readFileSync(manifest, "utf8").replace('"private": true', '"private": false'),
    );
    expect(() => bumpVersion(root, "fix")).toThrow("version drift");
    expect(readFileSync(join(root, "Cargo.toml"), "utf8")).toBe(cargoToml);
  } finally {
    rmSync(root, { recursive: true });
  }
});

test("bump validates pending notes before changing versions and consumes valid notes", () => {
  const root = copyWorkspace();
  try {
    const notes = join(root, ".changes");
    mkdirSync(notes);
    const note = join(notes, "selection.md");
    const changelog = join(root, "CHANGELOG.md");
    const original = readFileSync(changelog, "utf8");
    const cargo = readFileSync(join(root, "Cargo.toml"), "utf8");
    writeFileSync(note, "\n");
    expect(() => bumpVersion(root, "fix")).toThrow("one nonempty line");
    expect(readFileSync(join(root, "Cargo.toml"), "utf8")).toBe(cargo);
    expect(readFileSync(changelog, "utf8")).toBe(original);
    writeFileSync(note, "Select multiple conversations.\n");
    const version = bumpVersion(root, "fix");
    checkVersions(root);
    expect(readFileSync(changelog, "utf8")).toContain(
      `## ${version}\n\n- Select multiple conversations.`,
    );
    expect(existsSync(note)).toBe(false);
  } finally {
    rmSync(root, { recursive: true });
  }
});

test("stable promotion preserves exact receipt and rejects reuse or missing artifact", () => {
  const build = {
    version: "0.1.0",
    sourceCommit,
    buildId: "one",
    schemaVersion: 1 as const,
    buildChannel: "nightly" as const,
    target: "darwin" as const,
    arch: "aarch64" as const,
    artifact: {
      sha256: "a".repeat(64),
      size: 100,
      assetId: "immutable-123",
      signature: "synthetic-signature",
    },
    notes: "Reviewed baseline",
    pubDate: "2026-11-22T00:00:00Z",
  };
  expect(promote(build, null).build).toBe(build);
  for (const version of ["1.0.0", "1.2.3", "0.0.9"]) {
    expect(() => promote({ ...build, version }, null)).toThrow("M3 policy change");
  }
  for (const field of ["sourceCommit", "buildId"] as const) {
    const invalid = JSON.parse(JSON.stringify(build));
    delete invalid[field];
    expect(() => promote(invalid, null)).toThrow("receipt");
  }
  for (const fields of [{ sourceCommit: "short" }, { buildId: "" }]) {
    const invalid = JSON.parse(JSON.stringify({ ...build, ...fields }));
    expect(() => promote(invalid, null)).toThrow("receipt");
  }
  expect(() => promote(build, "0.1.0")).toThrow("increase version");
  expect(() => promote({ ...build, artifact: { ...build.artifact, sha256: "" } }, null)).toThrow(
    "receipt",
  );
});

test("approval bump derives the feature from Git and updates the workspace", () => {
  const root = copyWorkspace();
  const git = (...args: string[]): void => {
    const result = Bun.spawnSync(
      ["git", "-c", "user.name=Test", "-c", "user.email=test@example.invalid", ...args],
      { cwd: root },
    );
    expect(result.exitCode).toBe(0);
  };
  try {
    git("init", "--initial-branch=main");
    git("add", ".");
    git("commit", "-m", "chore(repo): initialize workspace");
    git("update-ref", "refs/remotes/origin/main", "HEAD");
    git("switch", "-c", "feat/example");
    const originalCargo = readFileSync(join(root, "Cargo.toml"), "utf8");
    expect(() => bumpFromCommits(root, [])).toThrow("No changes");
    expect(() => bumpFromCommits(root, ["--base", "missing"])).toThrow("fetch the base");
    expect(() => bumpFromCommits(root, ["--feature"])).toThrow("Usage");
    expect(readFileSync(join(root, "Cargo.toml"), "utf8")).toBe(originalCargo);
    git("commit", "--allow-empty", "-m", "feat(desktop): add example");
    const current = JSON.parse(readFileSync(join(root, "package.json"), "utf8")).version;
    for (const message of ["fix(repo): restore check ", "", " fix(repo): restore check", " "]) {
      git("commit", "--allow-empty", "--allow-empty-message", "--cleanup=verbatim", "-m", message);
      expect(() => bumpFromCommits(root, [])).toThrow("conventions");
      expect(readFileSync(join(root, "Cargo.toml"), "utf8")).toBe(originalCargo);
      git("reset", "--hard", "HEAD^");
    }
    expect(bumpFromCommits(root, [])).toBe(nextVersion(current, "feature"));
    checkVersions(root);
  } finally {
    rmSync(root, { recursive: true });
  }
});
