import { expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

test.each(["apps", "infra"])("a change under %s needs a changelog note", (folder) => {
  const cwd = mkdtempSync(join(tmpdir(), "hotkey-changelog-paths-"));
  const git = (...args: string[]) => {
    const result = Bun.spawnSync(
      ["git", "-c", "user.name=Test", "-c", "user.email=test@example.com", ...args],
      { cwd },
    );
    if (result.exitCode !== 0) {
      throw new Error(result.stderr.toString());
    }
  };

  try {
    git("init", "-b", "main");
    writeFileSync(join(cwd, "Cargo.toml"), '[workspace.package]\nversion = "0.1.0"\n');
    writeFileSync(join(cwd, "CHANGELOG.md"), "# Changelog\n");
    git("add", ".");
    git("commit", "--no-gpg-sign", "-m", "Base");
    git("switch", "-c", "candidate");
    mkdirSync(join(cwd, folder));
    writeFileSync(join(cwd, folder, "example.ts"), "export {};");
    git("add", folder);
    git("commit", "--no-gpg-sign", "-m", "Product change");

    const result = Bun.spawnSync(
      [process.execPath, join(import.meta.dir, "changelog-check.ts"), "main"],
      { cwd },
    );
    expect(result.stderr.toString()).toContain("Add a .changes/*.md note");
  } finally {
    rmSync(cwd, { recursive: true });
  }
});

test("skip option works with HEAD by default and with an explicit candidate", () => {
  const cwd = mkdtempSync(join(tmpdir(), "hotkey-changelog-check-"));
  const git = (...args: string[]) => {
    const result = Bun.spawnSync(
      ["git", "-c", "user.name=Test", "-c", "user.email=test@example.com", ...args],
      { cwd },
    );
    if (result.exitCode !== 0) {
      throw new Error(result.stderr.toString());
    }
  };
  const check = (...args: string[]) =>
    Bun.spawnSync([process.execPath, join(import.meta.dir, "changelog-check.ts"), ...args], {
      cwd,
    });

  try {
    git("init", "-b", "main");
    git("commit", "--no-gpg-sign", "--allow-empty", "-m", "Base");
    git("switch", "-c", "candidate");
    mkdirSync(join(cwd, "apps"));
    writeFileSync(join(cwd, "apps", "example.ts"), "export {};");
    git("add", "apps");
    git("commit", "--no-gpg-sign", "-m", "Product change");

    expect(check("main", "--skip-changelog").exitCode).toBe(0);

    mkdirSync(join(cwd, ".changes"));
    writeFileSync(join(cwd, ".changes", "invalid.md"), "");
    git("add", ".changes");
    git("commit", "--no-gpg-sign", "-m", "Invalid note");

    const defaultCandidate = check("main", "--skip-changelog");
    expect(defaultCandidate.exitCode).toBe(1);
    expect(defaultCandidate.stderr.toString()).toContain("one nonempty line");
    expect(check("main", "HEAD^", "--skip-changelog").exitCode).toBe(0);
  } finally {
    rmSync(cwd, { recursive: true });
  }
});
