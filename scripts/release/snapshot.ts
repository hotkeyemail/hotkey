export function git(...args: string[]): string {
  const result = Bun.spawnSync(["git", ...args], { stderr: "inherit" });
  if (result.exitCode !== 0) {
    throw new Error(`git ${args[0]} failed`);
  }
  return result.stdout.toString();
}

export function snapshotVersion(commit: string): string {
  const cargo = Bun.TOML.parse(git("show", `${commit}:Cargo.toml`)) as {
    workspace: { package: { version: string } };
  };
  return cargo.workspace.package.version;
}

export function resolveCommit(ref: string): string {
  return git("rev-parse", "--verify", "--end-of-options", `${ref}^{commit}`).trim();
}

export function notePaths(commit: string): string[] {
  return git("ls-tree", "-r", "--name-only", "-z", commit, "--", ".changes")
    .split("\0")
    .filter((path) => /^\.changes\/[^/]+\.md$/.test(path));
}
