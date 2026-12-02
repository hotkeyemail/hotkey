import type { DaySummary } from "../../../status/types";

export type SegmentKind = "up" | "degraded" | "down" | "nodata";

export interface Segment {
  kind: SegmentKind;
  percent: number;
}

export function daySegments(day: DaySummary): Segment[] {
  const total = day.up + day.degraded + day.down;
  if (total === 0) {
    return [{ kind: "nodata", percent: 100 }];
  }
  const segments: Segment[] = [
    { kind: "down", percent: (day.down / total) * 100 },
    { kind: "degraded", percent: (day.degraded / total) * 100 },
    { kind: "up", percent: (day.up / total) * 100 },
  ];
  return segments.filter((segment) => segment.percent > 0);
}
