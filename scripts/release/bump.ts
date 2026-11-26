import { readFileSync, unlinkSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { addChangelogVersion, validateNote } from "./changelog";
import { checkVersions } from "./check";
import { nextVersion, type ReleaseChange } from "./policy";
import { workspacePackagePaths } from "./workspace-packages";

interface Replacement {
  path: string;
  pattern: RegExp;
  replacement: string;
}

export function bumpVersion(root: string, change: ReleaseChange): string {
  const read = (path: string): string => readFileSync(resolve(root, path), "utf8");
  const cargo = Bun.TOML.parse(read("Cargo.toml")) as {
    workspace: { package: { version: string }; members: string[] };
  };
  checkVersions(root);
  const current = cargo.workspace.package.version;
  const next = nextVersion(current, change);

  const replacements: Replacement[] = [
    {
      path: "Cargo.toml",
      pattern: new RegExp(`(\\[workspace\\.package\\]\\nversion = ")${current}(")`),
      replacement: `$1${next}$2`,
    },
  ];
  for (const path of workspacePackagePaths(root, read)) {
    replacements.push({
      path,
      pattern: new RegExp(`^(  "version": ")${current}(")`, "m"),
      replacement: `$1${next}$2`,
    });
    if (path !== "package.json") {
      const key = path.slice(0, -"/package.json".length).replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
      replacements.push({
        path: "bun.lock",
        pattern: new RegExp(
          `("${key}": \\{\\n\\s+"name": "[^"]+",\\n\\s+"version": ")${current}(")`,
        ),
        replacement: `$1${next}$2`,
      });
    }
  }
  for (const member of cargo.workspace.members) {
    const manifest = Bun.TOML.parse(read(`${member}/Cargo.toml`)) as {
      package: { name: string };
    };
    replacements.push({
      path: "Cargo.lock",
      pattern: new RegExp(`(name = "${manifest.package.name}"\\nversion = ")${current}(")`),
      replacement: `$1${next}$2`,
    });
  }

  const tauriPath = "apps/desktop/src-tauri/tauri.conf.json";
  if (JSON.parse(read(tauriPath)).version !== undefined) {
    replacements.push({
      path: tauriPath,
      pattern: new RegExp(`^(  "version": ")${current}(")`, "m"),
      replacement: `$1${next}$2`,
    });
  }

  const contents = new Map<string, string>();
  for (const { path, pattern, replacement } of replacements) {
    const text = contents.get(path) ?? read(path);
    if (!pattern.test(text)) {
      throw new Error(`${path} does not carry version ${current} where expected`);
    }
    contents.set(path, text.replace(pattern, replacement));
  }
  const notePaths = [...new Bun.Glob(".changes/*.md").scanSync({ cwd: root, dot: true })].sort();
  if (notePaths.length > 0) {
    const notes = notePaths.map((path) => validateNote(path, read(path)));
    contents.set("CHANGELOG.md", addChangelogVersion(read("CHANGELOG.md"), next, notes));
  }

  for (const [path, text] of contents) {
    writeFileSync(resolve(root, path), text);
  }
  checkVersions(root);
  for (const path of notePaths) {
    unlinkSync(resolve(root, path));
  }
  return next;
}

export function parseReleaseChange(args: string[]): ReleaseChange {
  const flags = args.filter((arg) => arg !== "--");
  if (flags.some((arg) => arg !== "--feature" && arg !== "--breaking")) {
    throw new Error("Usage: release:bump [--feature | --breaking]");
  }
  if (flags.includes("--feature") && flags.includes("--breaking")) {
    throw new Error("Choose either --feature or --breaking");
  }
  if (flags.includes("--breaking")) {
    return "breaking";
  }
  return flags.includes("--feature") ? "feature" : "fix";
}

if (import.meta.main) {
  const change = parseReleaseChange(Bun.argv.slice(2));
  process.stdout.write(`${bumpVersion(resolve(import.meta.dir, "../.."), change)}\n`);
}
