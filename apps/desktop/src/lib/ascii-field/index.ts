/**
 * Pure math for the animated ASCII backdrop. Rendering lives in
 * `components/onboarding/ascii-background.tsx`; keeping the field here makes
 * it deterministic and testable.
 */

/** Glyphs ordered from empty to densest, all inside the bundled font's ASCII range. */
export const ASCII_RAMP = " .:-=+*#%@";

/**
 * Samples a slowly drifting, domain-warped wave field.
 * `x` and `y` are CSS pixels so the pattern stays isotropic for non-square cells.
 * Returns a value in [0, 1].
 */
export function sampleField(x: number, y: number, seconds: number): number {
  const warpedX = x + 40 * Math.sin(y * 0.011 + seconds * 0.31);
  const warpedY = y + 40 * Math.cos(x * 0.009 - seconds * 0.27);

  const horizontalWave = Math.sin(warpedX * 0.012 + seconds * 0.4);
  const verticalWave = Math.sin(warpedY * 0.016 - seconds * 0.33);
  const diagonalWave = Math.sin((warpedX + warpedY) * 0.008 + seconds * 0.22);

  const normalized = (horizontalWave + verticalWave + diagonalWave) / 6 + 0.5;
  // Half-strength smoothing keeps mid-tones; full smoothing leaves flat empty patches.
  const value = clamp01(normalized);
  return (value + smoothstep(0, 1, value)) / 2;
}

/** Maps a [0, 1] intensity onto an index into a ramp of `rampLength` glyphs. */
export function rampIndex(intensity: number, rampLength: number): number {
  return Math.min(rampLength - 1, Math.floor(clamp01(intensity) * rampLength));
}

export function clamp01(value: number): number {
  return Math.min(1, Math.max(0, value));
}

export function smoothstep(edgeStart: number, edgeEnd: number, value: number): number {
  const progress = clamp01((value - edgeStart) / (edgeEnd - edgeStart));
  return progress * progress * (3 - 2 * progress);
}
