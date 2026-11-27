import { expect, test } from "bun:test";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { classifyReleaseChange, detectReleaseChange, releaseBase } from "./change";

test("highest change wins regardless of commit order", () => {
  const fix = "fix(desktop): restore selection";
  const feature = "feat(desktop): add search";
  const breaking = "refactor(engine)!: replace storage";
  expect(classifyReleaseChange([fix, "docs(repo): update guide"])).toBe("fix");
  expect(classifyReleaseChange([fix, feature])).toBe("feature");
  expect(classifyReleaseChange([feature, fix])).toBe("feature");
  expect(classifyReleaseChange([breaking, feature, fix])).toBe("breaking");
  expect(classifyReleaseChange([fix, feature, breaking])).toBe("breaking");
  expect(classifyReleaseChange([`${fix}\n\nBREAKING CHANGE: reset settings`])).toBe("breaking");
  expect(classifyReleaseChange([`${fix}\n\nBREAKING-CHANGE: reset settings`])).toBe("breaking");
  expect(classifyReleaseChange([`${fix}\n\nDiscuss feat(engine) in prose.`])).toBe("fix");
});

test("release commits are ignored and empty or invalid ranges fail", () => {
  const release = "chore(release): bump version to 0.2.0";
  expect(classifyReleaseChange([release, "fix(repo): restore check"])).toBe("fix");
  expect(() => classifyReleaseChange([release])).toThrow("No changes");
  expect(() => classifyReleaseChange([])).toThrow("No changes");
  expect(() => classifyReleaseChange(["add search"])).toThrow("conventions");
});

test("default and explicit bases work; obsolete or invalid flags fail", () => {
  expect(releaseBase([])).toBe("origin/main");
  expect(releaseBase(["--", "--base", "origin/feat/dependency"])).toBe("origin/feat/dependency");
  for (const args of [["--feature"], ["--breaking"], ["--base"], ["--base", "--all"], ["main"]]) {
    expect(() => releaseBase(args)).toThrow("Usage");
  }
});

test("Git detection excludes base history and merges, honors dependent bases and fails safely", () => {
  const root = mkdtempSync(join(tmpdir(), "hotkey-release-commits-"));
  const git = (...args: string[]): string => {
    const result = Bun.spawnSync(
      ["git", "-c", "user.name=Test", "-c", "user.email=test@example.invalid", ...args],
      { cwd: root },
    );
    expect(result.exitCode).toBe(0);
    return result.stdout.toString().trim();
  };
  try {
    git("init", "--initial-branch=main");
    git("commit", "--allow-empty", "-m", "feat(repo): initialize workspace");
    git("update-ref", "refs/remotes/origin/main", "HEAD");
    expect(() => detectReleaseChange(root, "origin/main")).toThrow("No changes");
    expect(() => detectReleaseChange(root, "missing-base")).toThrow("fetch the base");
    git("switch", "-c", "fix/example");
    git("commit", "--allow-empty", "-m", "fix(repo): restore check");
    expect(detectReleaseChange(root, "origin/main")).toBe("fix");
    git("commit", "--allow-empty", "-m", "feat(repo): add command");
    expect(detectReleaseChange(root, "origin/main")).toBe("feature");
    git("branch", "dependency");
    git("commit", "--allow-empty", "-m", "fix(repo): restore command");
    expect(detectReleaseChange(root, "dependency")).toBe("fix");
    git("commit", "--allow-empty", "-m", "chore(release): bump version to 0.2.0");
    expect(detectReleaseChange(root, "dependency")).toBe("fix");
    git("switch", "-c", "side", "dependency");
    git("commit", "--allow-empty", "-m", "docs(repo): describe command");
    git("switch", "fix/example");
    expect(() => detectReleaseChange(root, "side")).toThrow("rebase the PR");
    git("merge", "--no-ff", "side", "-m", "feat(repo)!: misleading merge title");
    expect(detectReleaseChange(root, "dependency")).toBe("fix");
    git(
      "commit",
      "--allow-empty",
      "-m",
      "fix(repo): replace command",
      "-m",
      "BREAKING CHANGE: remove old command",
    );
    expect(detectReleaseChange(root, "dependency")).toBe("breaking");
  } finally {
    rmSync(root, { recursive: true });
  }
});
