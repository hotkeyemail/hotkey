import { compareVersions, readChangelog, validateNote } from "./changelog";
import { git, notePaths, resolveCommit, snapshotVersion } from "./snapshot";

const args = Bun.argv.slice(2);
const options = args.filter((arg) => arg.startsWith("-"));
const [base, candidate = "HEAD", ...extra] = args.filter((arg) => !arg.startsWith("-"));
if (!base || extra.length > 0 || options.some((option) => option !== "--skip-changelog")) {
  throw new Error(
    "Usage: bun run release:changelog-check <base-ref> [candidate-ref] [--skip-changelog]",
  );
}

const commit = resolveCommit(candidate);
const mergeBase = git("merge-base", resolveCommit(base), commit).trim();
const changedPaths = git("diff", "--no-renames", "--name-only", "-z", mergeBase, commit).split(
  "\0",
);
const pending = notePaths(commit).filter((path) => changedPaths.includes(path));
for (const path of pending) {
  validateNote(path, git("show", `${commit}:${path}`));
}

const modifiedManifests = new Set(
  git("diff", "--diff-filter=M", "--no-renames", "--name-only", "-z", mergeBase, commit).split(
    "\0",
  ),
);
const relevant = changedPaths.some((path) => {
  if (!/^(apps|crates|infra|packages)\//.test(path) || /(?:^|\/)docs\/|\.md$/i.test(path)) {
    return false;
  }
  if (modifiedManifests.has(path) && /\/(?:package|tauri\.conf)\.json$/.test(path)) {
    return manifestWithoutVersion(mergeBase, path) !== manifestWithoutVersion(commit, path);
  }
  return true;
});
if (relevant && pending.length === 0 && !options.includes("--skip-changelog")) {
  const version = snapshotVersion(commit);
  const before = readChangelog(git("show", `${mergeBase}:CHANGELOG.md`));
  const after = readChangelog(git("show", `${commit}:CHANGELOG.md`));
  if (
    compareVersions(version, snapshotVersion(mergeBase)) <= 0 ||
    before.has(version) ||
    !after.get(version)
  ) {
    throw new Error(
      "Add a .changes/*.md note or apply the skip-changelog label for internal changes",
    );
  }
}

function manifestWithoutVersion(commit: string, path: string): string {
  const manifest = JSON.parse(git("show", `${commit}:${path}`)) as Record<string, unknown>;
  delete manifest.version;
  return JSON.stringify(manifest);
}
