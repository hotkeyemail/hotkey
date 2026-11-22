import { expect, test } from "bun:test";
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { checkVersions } from "./check";
import { allocate, eligible, parseVersion, promote } from "./policy";

const sourceCommit = "a".repeat(40);
const first = allocate({ reservations: [], sourceCommit, buildId: "one", breaking: false });
test("baseline, patch, declared breaking and failed reservations consume numbers", () => {
  expect(first.version).toBe("0.1.0");
  const second = allocate({ reservations: [first], sourceCommit, buildId: "two", breaking: false });
  expect(second.version).toBe("0.1.1");
  expect(
    allocate({ reservations: [first, second], sourceCommit, buildId: "three", breaking: true })
      .version,
  ).toBe("0.2.0");
  expect(() =>
    allocate({ reservations: [first], sourceCommit, buildId: "one", breaking: false }),
  ).toThrow();
  expect(() =>
    allocate({ reservations: [second, first], sourceCommit, buildId: "three", breaking: false }),
  ).toThrow();
});
test("reject suffixes, unsafe values and unauthorized major", () => {
  for (const version of ["01.1.0", "0.1.0-nightly.1", "0.1.0+build", "0.1.9007199254740992"]) {
    expect(() => parseVersion(version)).toThrow();
  }
  expect(() =>
    allocate({
      reservations: [{ ...first, version: "1.0.0" }],
      sourceCommit,
      buildId: "two",
      breaking: false,
    }),
  ).toThrow();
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
test("workspace check detects real manifest drift", () => {
  checkVersions(join(import.meta.dir, "../.."));
  const root = mkdtempSync(join(tmpdir(), "hotkey-version-"));
  try {
    cpSync(join(import.meta.dir, "../../Cargo.lock"), join(root, "Cargo.lock"));
    for (const path of ["crates", "apps", "packages"]) {
      cpSync(join(import.meta.dir, "../..", path), join(root, path), {
        recursive: true,
        filter: (source) =>
          !source.includes("node_modules") &&
          !source.includes("/target") &&
          !source.includes("/dist"),
      });
    }
    for (const path of ["package.json", "bun.lock", "Cargo.toml"]) {
      cpSync(join(import.meta.dir, "../..", path), join(root, path));
    }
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

test("stable promotion preserves exact receipt and rejects reuse or missing artifact", () => {
  const build = {
    ...first,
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
  for (const field of ["sourceCommit", "buildId", "breaking"] as const) {
    const invalid = JSON.parse(JSON.stringify(build));
    delete invalid[field];
    expect(() => promote(invalid, null)).toThrow("receipt");
  }
  for (const fields of [{ sourceCommit: "short" }, { buildId: "" }, { breaking: "false" }]) {
    const invalid = JSON.parse(JSON.stringify({ ...build, ...fields }));
    expect(() => promote(invalid, null)).toThrow("receipt");
  }
  expect(() => promote(build, "0.1.0")).toThrow("increase version");
  expect(() => promote({ ...build, artifact: { ...build.artifact, sha256: "" } }, null)).toThrow(
    "receipt",
  );
});
