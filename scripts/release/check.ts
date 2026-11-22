import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { parseVersion } from "./policy";

export function checkVersions(root: string): void {
  const read = (path: string): string => readFileSync(resolve(root, path), "utf8");
  const cargo = Bun.TOML.parse(read("Cargo.toml")) as {
    workspace: { package: { version: string }; members: string[] };
  };
  const version = cargo.workspace.package.version;
  parseVersion(version);
  const lock = Bun.TOML.parse(read("Cargo.lock")) as {
    package: { name: string; version: string; source?: string }[];
  };
  for (const member of cargo.workspace.members) {
    const manifest = Bun.TOML.parse(read(`${member}/Cargo.toml`)) as {
      package: { name: string; version: { workspace: boolean } };
    };
    if (manifest.package.version.workspace !== true) {
      throw new Error(`${member} must inherit workspace version`);
    }
    const entry = lock.package.find(
      (entry) => entry.name === manifest.package.name && !entry.source,
    );
    if (entry?.version !== version) {
      throw new Error(`${member} Cargo.lock version drift`);
    }
  }
  const rootPackage = JSON.parse(read("package.json"));
  const paths = ["package.json"];
  for (const pattern of rootPackage.workspaces) {
    for (const path of new Bun.Glob(`${pattern}/package.json`).scanSync({ cwd: root })) {
      paths.push(path);
    }
  }
  const bunLock = JSON.parse(read("bun.lock").replace(/,\s*([}\]])/g, "$1"));
  for (const path of paths) {
    const pkg = JSON.parse(read(path));
    const key = path === "package.json" ? "" : path.slice(0, -13);
    if (
      pkg.private !== true ||
      pkg.version !== version ||
      (key !== "" && bunLock.workspaces[key]?.version !== version)
    ) {
      throw new Error(`${path} private package or lock version drift`);
    }
  }
  const tauri = JSON.parse(read("apps/desktop/src-tauri/tauri.conf.json"));
  if (tauri.version !== undefined && tauri.version !== version) {
    throw new Error("Tauri version must inherit Cargo or match workspace");
  }
}

if (import.meta.main) {
  checkVersions(resolve(import.meta.dir, "../.."));
}
