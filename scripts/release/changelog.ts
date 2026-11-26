import { parseVersion } from "./policy";

export function readChangelog(markdown: string): Map<string, string> {
  const headings = [
    ...markdown.matchAll(/^## (\d+\.\d+\.\d+)(?: — baseline \(not published\))?\r?$/gm),
  ];
  const sections = new Map<string, string>();
  for (const [index, heading] of headings.entries()) {
    const version = heading[1];
    parseVersion(version);
    if (sections.has(version)) {
      throw new Error(`Duplicate changelog version ${version}`);
    }
    sections.set(
      version,
      markdown.slice(heading.index + heading[0].length, headings[index + 1]?.index).trim(),
    );
  }
  return sections;
}

export function validateNote(path: string, note: string): string {
  const text = note.trim();
  if (!text || /\r|\n/.test(text)) {
    throw new Error(`${path} must contain one nonempty line of release notes`);
  }
  return text;
}

export function addChangelogVersion(markdown: string, version: string, notes: string[]): string {
  if (readChangelog(markdown).has(version)) {
    throw new Error(`Changelog already contains version ${version}`);
  }
  const heading = /^## Unreleased\r?$/m.exec(markdown);
  if (!heading) {
    throw new Error("CHANGELOG.md needs an Unreleased heading");
  }
  const firstVersion = markdown.indexOf("\n## ", heading.index + heading[0].length);
  const insertAt = firstVersion === -1 ? markdown.length : firstVersion;
  const entry = notes.map((note) => `- ${note}`).join("\n");
  return (
    `${markdown.slice(0, insertAt).trimEnd()}\n\n## ${version}\n\n${entry}\n\n${markdown.slice(insertAt).trimStart()}`.trimEnd() +
    "\n"
  );
}

export function compareVersions(left: string, right: string): number {
  const rightParts = parseVersion(right);
  for (const [index, part] of parseVersion(left).entries()) {
    if (part !== rightParts[index]) {
      return part - rightParts[index];
    }
  }
  return 0;
}
