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

export interface Reservation {
  version: string;
  sourceCommit: string;
  buildId: string;
  breaking: boolean;
}

export interface AllocationInput {
  reservations: Reservation[];
  sourceCommit: string;
  buildId: string;
  breaking: boolean;
}

export function allocate(input: AllocationInput): Reservation {
  if (typeof input.breaking !== "boolean" || !Array.isArray(input.reservations)) {
    throw new Error("Expected reservations array and explicit breaking boolean");
  }
  if (!/^[a-f0-9]{40}$/.test(input.sourceCommit) || !/^[A-Za-z0-9_-]{1,100}$/.test(input.buildId)) {
    throw new Error("Expected full source SHA and unique build ID");
  }
  let previous = "0.0.0";
  const ids = new Set<string>();
  for (const reservation of input.reservations) {
    if (
      typeof reservation.breaking !== "boolean" ||
      !/^[a-f0-9]{40}$/.test(reservation.sourceCommit) ||
      !/^[A-Za-z0-9_-]{1,100}$/.test(reservation.buildId)
    ) {
      throw new Error("Invalid reservation identity");
    }
    const current = parseVersion(reservation.version);
    const prior = parseVersion(previous);
    const firstDifference = current.findIndex((part, index) => part !== prior[index]);
    if (
      firstDifference < 0 ||
      current[firstDifference] < prior[firstDifference] ||
      ids.has(reservation.buildId)
    ) {
      throw new Error("Ledger must have increasing versions and unique build IDs");
    }
    if (current[0] !== 0 || current[1] < 1) {
      throw new Error("1.0 requires the public M3 policy change");
    }
    ids.add(reservation.buildId);
    previous = reservation.version;
  }
  if (ids.has(input.buildId)) {
    throw new Error("Build ID already reserved: reconcile existing reservation");
  }
  const [major, minor, patch] = parseVersion(previous);
  const version =
    input.reservations.length === 0
      ? "0.1.0"
      : input.breaking
        ? `${major}.${minor + 1}.0`
        : `${major}.${minor}.${patch + 1}`;
  parseVersion(version);
  return {
    version,
    sourceCommit: input.sourceCommit,
    buildId: input.buildId,
    breaking: input.breaking,
  };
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

export interface BuildMetadata extends Reservation {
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
    typeof build.breaking !== "boolean" ||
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
