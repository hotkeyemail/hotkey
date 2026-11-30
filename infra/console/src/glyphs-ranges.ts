export const glyphsRanges = {
  "1h": { seconds: 3600, step: 300, label: "Last hour" },
  "24h": { seconds: 86400, step: 3600, label: "Last 24 hours" },
  "7d": { seconds: 604800, step: 21600, label: "Last 7 days" },
  "30d": { seconds: 2592000, step: 86400, label: "Last 30 days" },
} as const;

export type GlyphsRange = keyof typeof glyphsRanges;

export function parseGlyphsRange(value: unknown): GlyphsRange {
  return typeof value === "string" && Object.hasOwn(glyphsRanges, value)
    ? (value as GlyphsRange)
    : "24h";
}
