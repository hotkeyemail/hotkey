import { subjectProblems } from "../conventions/policy";
import type { ReleaseChange } from "./policy";

export function classifyReleaseChange(messages: string[]): ReleaseChange {
  let change: ReleaseChange = "fix";
  let changes = 0;
  for (const message of messages) {
    const subject = message.split("\n", 1)[0] ?? "";
    if (/^chore\(release\): bump version to \d+\.\d+\.\d+$/.test(subject)) {
      continue;
    }
    if (subjectProblems(subject).length > 0) {
      throw new Error("Cannot classify release: commits must follow repository conventions");
    }
    changes += 1;
    if (/^[a-z]+\([^)]+\)!: /.test(subject) || /^BREAKING[ -]CHANGE: /m.test(message)) {
      change = "breaking";
    } else if (subject.startsWith("feat(") && change !== "breaking") {
      change = "feature";
    }
  }
  if (changes === 0) {
    throw new Error("No changes to release relative to the base");
  }
  return change;
}

export function detectReleaseChange(root: string, base: string): ReleaseChange {
  const git = (...args: string[]): string => {
    const result = Bun.spawnSync(["git", ...args], { cwd: root });
    if (result.exitCode !== 0) {
      throw new Error(
        "Cannot read release commits; fetch the base and rebase the PR before bumping",
      );
    }
    return result.stdout.toString().trimEnd();
  };
  const baseCommit = git("rev-parse", "--verify", "--end-of-options", `${base}^{commit}`);
  git("merge-base", "--is-ancestor", baseCommit, "HEAD");
  const messages = git("log", "--no-merges", "--format=%B%x00", `${baseCommit}..HEAD`)
    .split("\0")
    .map((message) => message.trim())
    .filter(Boolean);
  return classifyReleaseChange(messages);
}

export function releaseBase(args: string[]): string {
  const flags = args.filter((arg) => arg !== "--");
  if (flags.length === 0) {
    return "origin/main";
  }
  if (flags.length === 2 && flags[0] === "--base" && flags[1] && !flags[1].startsWith("-")) {
    return flags[1];
  }
  throw new Error("Usage: release:bump [--base <base-ref>]");
}
