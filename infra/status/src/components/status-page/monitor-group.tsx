import { Collapsible, CollapsibleContent, CollapsibleTrigger, Status } from "@hotkey/ui";
import type { IncidentSnapshot, MonitorSnapshot } from "../../status/types";
import { HEALTH_LABELS } from "./helpers/labels";
import { MonitorCard } from "./monitor-card";

export function MonitorGroup({
  name,
  monitors,
  incidents,
  generatedAt,
}: {
  name: string;
  monitors: readonly MonitorSnapshot[];
  incidents: readonly IncidentSnapshot[];
  generatedAt: string;
}) {
  const worst = monitors.some((monitor) => monitor.health === "down")
    ? "down"
    : monitors.some((monitor) => monitor.health === "degraded")
      ? "degraded"
      : monitors.every((monitor) => monitor.health === "up")
        ? "up"
        : "unknown";
  return (
    <Collapsible defaultOpen className="space-y-3">
      <CollapsibleTrigger className="flex w-full items-center gap-2 text-left text-base font-semibold">
        <Status variant={HEALTH_LABELS[worst].tone} size="lg" />
        {name}
        <span className="text-sm font-normal text-muted-foreground">{monitors.length}</span>
      </CollapsibleTrigger>
      <CollapsibleContent className="space-y-3">
        {monitors.map((monitor) => (
          <MonitorCard
            key={monitor.id}
            monitor={monitor}
            incidents={incidents}
            generatedAt={generatedAt}
          />
        ))}
      </CollapsibleContent>
    </Collapsible>
  );
}
