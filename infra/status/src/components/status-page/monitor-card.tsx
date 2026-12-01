import { Card, Collapsible, CollapsibleContent, CollapsibleTrigger, Status } from "@hotkey/ui";
import { MetricChart } from "@hotkey/ui/charts";
import type { IncidentSnapshot, MonitorSnapshot } from "../../status/types";
import { DayBar } from "./day-bar";
import { formatDay, formatUptime } from "./helpers/format";
import { HEALTH_LABELS } from "./helpers/labels";
import { MONITOR_ICONS } from "./helpers/monitor-icons";

const CHART_DAYS = 30;

interface MonitorCardProps {
  monitor: MonitorSnapshot;
  incidents: readonly IncidentSnapshot[];
  generatedAt: string;
}

export function MonitorCard({ monitor, incidents, generatedAt }: MonitorCardProps) {
  const label = HEALTH_LABELS[monitor.health];
  const Icon = MONITOR_ICONS[monitor.icon];
  const measured = monitor.health !== "planned" && monitor.uptimePercent !== null;
  const points = monitor.days
    .slice(-CHART_DAYS)
    .flatMap((day) =>
      day.medianMs === null ? [] : [{ label: formatDay(day.day), value: day.medianMs }],
    );
  return (
    <Card data-slot="monitor-card" className="space-y-4 p-6">
      <div className="flex items-center justify-between gap-4">
        <h3 className="flex items-center gap-3 text-lg font-medium">
          <Icon aria-hidden="true" className="size-6 text-muted-foreground" />
          {monitor.name}
        </h3>
        <p className="flex items-center gap-2.5 text-lg tabular-nums">
          <Status variant={label.tone} size="lg" />
          {measured ? <span className="sr-only">{label.title}: </span> : null}
          {measured ? formatUptime(monitor.uptimePercent) : label.title}
        </p>
      </div>
      <DayBar
        monitorId={monitor.id}
        days={monitor.days}
        incidents={incidents}
        generatedAt={generatedAt}
      />
      <div className="flex justify-between text-sm text-muted-foreground">
        <span>{monitor.days.length} days ago</span>
        <span>Today</span>
      </div>
      {points.length > 0 ? (
        <Collapsible>
          <CollapsibleTrigger className="text-sm text-muted-foreground underline underline-offset-4 hover:text-foreground">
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
