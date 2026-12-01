import { Tooltip, TooltipContent, TooltipTrigger } from "@hotkey/ui";
import type { DaySummary, IncidentSnapshot } from "../../status/types";
import { daySegments, type SegmentKind } from "./helpers/day-bar";
import { dayEvents } from "./helpers/day-events";
import {
  formatDay,
  formatDuration,
  formatMinutes,
  formatRange,
  formatUptime,
} from "./helpers/format";
import { stagger } from "./helpers/motion";

const SEGMENT_CLASSES: Record<SegmentKind, string> = {
  up: "bg-success",
  degraded: "bg-warning",
  down: "bg-destructive",
  nodata: "bg-muted",
};

interface DayBarProps {
  monitorId: string;
  days: readonly DaySummary[];
  incidents: readonly IncidentSnapshot[];
  generatedAt: string;
}

export function DayBar({ monitorId, days, incidents, generatedAt }: DayBarProps) {
  return (
    <ul
      className="flex h-12 gap-px sm:gap-[3px]"
      aria-label={`Availability for the last ${days.length} days`}
    >
      {days.map((day, index) => (
        <li key={day.day} className="min-w-0 flex-1" style={stagger(index)}>
          <Tooltip>
            <TooltipTrigger
              render={
                <button
                  type="button"
                  aria-label={`${formatDay(day.day)}: ${formatUptime(day.uptimePercent)}`}
                  className="day-column flex h-full w-full flex-col overflow-hidden focus-visible:outline-2 focus-visible:outline-ring"
                />
              }
            >
              {daySegments(day).map((segment) => (
                <span
                  key={segment.kind}
                  className={SEGMENT_CLASSES[segment.kind]}
                  style={{ height: `${segment.percent}%` }}
                />
              ))}
            </TooltipTrigger>
            <TooltipContent
              arrow={false}
              className="block min-w-80 max-w-md border border-border bg-card p-0 text-sm text-card-foreground shadow-md"
            >
              <DayCard day={day} events={dayEvents(day.day, monitorId, incidents, generatedAt)} />
            </TooltipContent>
          </Tooltip>
        </li>
      ))}
    </ul>
  );
}

function DayCard({ day, events }: { day: DaySummary; events: ReturnType<typeof dayEvents> }) {
  const rows = [
    { kind: "down" as const, label: "Error", minutes: day.down },
    { kind: "degraded" as const, label: "Degraded", minutes: day.degraded },
    { kind: "up" as const, label: "Normal", minutes: day.up },
  ].filter((row) => row.minutes > 0);
  return (
    <div>
      <p className="border-b border-border px-4 py-3 text-base">{formatDay(day.day)}</p>
      {day.status === "nodata" ? (
        <p className="px-4 py-3 text-muted-foreground">No data</p>
      ) : (
        <ul className="space-y-1.5 px-4 py-3">
          {rows.map((row) => (
            <li key={row.kind} className="flex items-center justify-between gap-6">
              <span className="flex items-center gap-2">
                <span className={`size-3 ${SEGMENT_CLASSES[row.kind]}`} />
                {row.label}
              </span>
              <span className="tabular-nums text-muted-foreground">
                {formatMinutes(row.minutes)}
              </span>
            </li>
          ))}
        </ul>
      )}
      {events.length > 0 ? (
        <ul className="space-y-2 border-t border-border px-4 py-3">
          {events.map((event) => (
            <li key={event.from}>
              <p className="flex items-center gap-2 text-muted-foreground">
                <span className="size-3 bg-destructive" />
                Downtime
              </p>
              <p className="flex items-baseline justify-between gap-4 text-xs text-muted-foreground">
                <span>{formatRange(event.from, event.to)}</span>
                <span className="shrink-0 tabular-nums">
                  {formatDuration(event.from, event.to)}
                </span>
              </p>
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}
