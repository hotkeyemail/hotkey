import { Tooltip, TooltipContent, TooltipTrigger } from "@hotkey/ui";
import type { DaySummary } from "../../status/types";
import { daySegments, type SegmentKind } from "./helpers/day-bar";
import { formatDay, formatUptime } from "./helpers/format";

const SEGMENT_CLASSES: Record<SegmentKind, string> = {
  up: "bg-success",
  degraded: "bg-warning",
  down: "bg-destructive",
  nodata: "bg-muted",
};

export function DayBar({ days }: { days: readonly DaySummary[] }) {
  return (
    <ul className="flex h-8 gap-px" aria-label={`Availability for the last ${days.length} days`}>
      {days.map((day) => (
        <li key={day.day} className="min-w-0 flex-1">
          <Tooltip>
            <TooltipTrigger
              render={
                <button
                  type="button"
                  aria-label={`${formatDay(day.day)}: ${formatUptime(day.uptimePercent)}`}
                  className="flex h-full w-full flex-col overflow-hidden focus-visible:outline-2 focus-visible:outline-ring"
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
            <TooltipContent>
              <DayDetails day={day} />
            </TooltipContent>
          </Tooltip>
        </li>
      ))}
    </ul>
  );
}

function DayDetails({ day }: { day: DaySummary }) {
  if (day.status === "nodata") {
    return (
      <p>
        {formatDay(day.day)}
        <br />
        No data
      </p>
    );
  }
  return (
    <p>
      {formatDay(day.day)}
      <br />
      {formatUptime(day.uptimePercent)} available
      <br />
      {day.down} failed, {day.degraded} slow of {day.up + day.degraded + day.down} checks
    </p>
  );
}
