export function parseVersion(version: string): number[] {
  if (!/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(version)) {
    throw new Error("Expected plain MAJOR.MINOR.PATCH");
  }
  const parts = version.split(".").map(Number);
  if (parts.some((part) => !Number.isSafeInteger(part))) {
    throw new Error("Version exceeds safe integer range");
  }
  return parts;
}

export type ReleaseChange = "fix" | "feature" | "breaking";

export function nextVersion(version: string, change: ReleaseChange): string {
  const [major, minor, patch] = parseVersion(version);
  if (major !== 0) {
    throw new Error("1.0 requires the public M3 policy change");
  }
  return change === "fix" ? `${major}.${minor}.${patch + 1}` : `${major}.${minor + 1}.0`;
}

export interface EligibilityInput {
  now: string;
  lastSuccessfulNightly: string | null;
  changedPaths: string[];
  manual: boolean;
}

export function eligible(input: EligibilityInput): boolean {
  if (
    typeof input.manual !== "boolean" ||
    !Array.isArray(input.changedPaths) ||
    input.changedPaths.some((path) => typeof path !== "string")
  ) {
    throw new Error("Expected manual boolean and changed paths");
  }
  const now = Date.parse(input.now);
  const last =
    input.lastSuccessfulNightly === null ? null : Date.parse(input.lastSuccessfulNightly);
  if (!Number.isFinite(now) || (last !== null && (!Number.isFinite(last) || last > now))) {
    throw new Error("Invalid scheduler timestamps");
  }
  const relevant = input.changedPaths.some(
    (path) => !path.startsWith("docs/") && !path.includes("/docs/") && !/\.md$/i.test(path),
  );
  return input.manual || (relevant && (last === null || now - last >= 72 * 60 * 60 * 1000));
}

export interface BuildMetadata {
  version: string;
  sourceCommit: string;
  buildId: string;
  schemaVersion: 1;
  buildChannel: "nightly";
  target: "darwin";
  arch: "aarch64";
  artifact: { sha256: string; size: number; assetId: string; signature: string };
  notes: string;
  pubDate: string;
}

// Promotion only adds distribution membership; the caller retains the original receipt.
export function promote(
  build: BuildMetadata,
  currentStable: string | null,
): { channel: "stable"; build: BuildMetadata } {
  const version = parseVersion(build.version);
  if (version[0] !== 0 || version[1] < 1) {
    throw new Error("1.0 requires the public M3 policy change");
  }
  if (currentStable !== null) {
    const stable = parseVersion(currentStable);
    const difference = version.findIndex((part, index) => part !== stable[index]);
    if (difference < 0 || version[difference] < stable[difference]) {
      throw new Error("Stable promotion must increase version");
    }
  }
  if (
    typeof build.sourceCommit !== "string" ||
    !/^[a-f0-9]{40}$/.test(build.sourceCommit) ||
    typeof build.buildId !== "string" ||
    !/^[A-Za-z0-9_-]{1,100}$/.test(build.buildId) ||
    build.schemaVersion !== 1 ||
    build.buildChannel !== "nightly" ||
    build.target !== "darwin" ||
    build.arch !== "aarch64" ||
    !/^[a-f0-9]{64}$/.test(build.artifact.sha256) ||
    !Number.isSafeInteger(build.artifact.size) ||
    build.artifact.size <= 0 ||
    !build.artifact.assetId ||
    !build.artifact.signature ||
    !build.notes.trim() ||
    !/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/.test(build.pubDate) ||
    !Number.isFinite(Date.parse(build.pubDate))
  ) {
    throw new Error("Incomplete immutable build receipt");
  }
  return { channel: "stable", build };
}
