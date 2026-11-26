import { compareVersions, readChangelog, validateNote } from "./changelog";

import { git, notePaths, resolveCommit, snapshotVersion } from "./snapshot";

const [baseline, candidate = "HEAD", ...extra] = Bun.argv.slice(2);
if (!baseline || extra.length > 0) {
  throw new Error("Usage: bun run release:preview <previous-nightly-version> [candidate-ref]");
}

const commit = resolveCommit(candidate);
const version = snapshotVersion(commit);
if (compareVersions(baseline, version) > 0) {
  throw new Error("The baseline is newer than the candidate");
}

const sections = readChangelog(git("show", `${commit}:CHANGELOG.md`));
const notes = [...sections]
  .filter(([entry]) => compareVersions(entry, baseline) > 0 && compareVersions(entry, version) <= 0)
  .sort(([left], [right]) => compareVersions(right, left))
  .map(([entry, body]) => `## ${entry}\n\n${body}`);

const pending = notePaths(commit).map(
  (path) => `- ${validateNote(path, git("show", `${commit}:${path}`))}`,
);
if (pending.length > 0) {
  notes.unshift(`## Pending PR notes\n\n${pending.join("\n")}`);
}

const baselineLabel = baseline === "0.1.0" ? "0.1.0 (unpublished baseline)" : baseline;
const body = [
  `# Hotkey ${version}`,
  `Changes since ${baselineLabel}\n\nSource commit: \`${commit}\``,
  ...notes,
].join("\n\n");
process.stdout.write(`${body}\n`);
