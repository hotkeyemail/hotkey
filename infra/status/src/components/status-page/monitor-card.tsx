import { Card, Status } from "@hotkey/ui";
import type { IncidentSnapshot, MonitorSnapshot } from "../../status/types";
import { DayBar } from "./day-bar";
import { formatUptime } from "./helpers/format";
import { HEALTH_LABELS } from "./helpers/labels";
import { MONITOR_ICONS } from "./helpers/monitor-icons";
import { ResponseTime } from "./response-time";

interface MonitorCardProps {
  monitor: MonitorSnapshot;
  incidents: readonly IncidentSnapshot[];
  generatedAt: string;
}

export function MonitorCard({ monitor, incidents, generatedAt }: MonitorCardProps) {
  const label = HEALTH_LABELS[monitor.health];
  const Icon = MONITOR_ICONS[monitor.icon];
  const measured = monitor.health !== "planned" && monitor.uptimePercent !== null;
  return (
    <Card data-slot="monitor-card" className="card-hover space-y-4 p-4 sm:p-6">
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
      <ResponseTime latency={monitor.latency} />
    </Card>
  );
}
