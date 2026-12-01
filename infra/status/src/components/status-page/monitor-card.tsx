import { Card, Collapsible, CollapsibleContent, CollapsibleTrigger, Status } from "@hotkey/ui";
import { MetricChart } from "@hotkey/ui/charts";
import type { MonitorSnapshot } from "../../status/types";
import { DayBar } from "./day-bar";
import { formatDay, formatUptime } from "./helpers/format";
import { HEALTH_LABELS } from "./helpers/labels";

const CHART_DAYS = 30;

export function MonitorCard({ monitor }: { monitor: MonitorSnapshot }) {
  const label = HEALTH_LABELS[monitor.health];
  const points = monitor.days
    .slice(-CHART_DAYS)
    .flatMap((day) =>
      day.medianMs === null ? [] : [{ label: formatDay(day.day), value: day.medianMs }],
    );
  return (
    <Card data-slot="monitor-card" className="space-y-3">
      <div className="flex items-center justify-between gap-3">
        <h3 className="flex items-center gap-2 text-sm font-medium">
          <Status variant={label.tone} />
          {monitor.name}
        </h3>
        <p className="text-xs text-muted-foreground">
          <span className="sr-only">Status: </span>
          {label.title}
        </p>
      </div>
      <DayBar days={monitor.days} />
      <div className="flex justify-between text-xs text-muted-foreground">
        <span>{monitor.days.length} days ago</span>
        <span className="tabular-nums">{formatUptime(monitor.uptimePercent)} uptime</span>
        <span>Today</span>
      </div>
      {points.length > 0 ? (
        <Collapsible>
          <CollapsibleTrigger className="text-xs text-muted-foreground underline-offset-4 hover:underline">
            Response time
          </CollapsibleTrigger>
          <CollapsibleContent className="pt-3">
            <MetricChart
              label="Median response time (ms)"
              period={`Last ${CHART_DAYS} days`}
              points={points}
            />
          </CollapsibleContent>
        </Collapsible>
      ) : null}
    </Card>
  );
}
