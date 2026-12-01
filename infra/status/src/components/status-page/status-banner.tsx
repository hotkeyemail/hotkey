import { Card, Status } from "@hotkey/ui";
import type { OverallStatus } from "../../status/types";
import { OVERALL_LABELS } from "./helpers/labels";
import { TimestampTooltip } from "./timestamp-tooltip";

export function StatusBanner({
  overall,
  lastCheckAt,
}: {
  overall: OverallStatus;
  lastCheckAt: string | null;
}) {
  const label = OVERALL_LABELS[overall];
  return (
    <Card data-slot="status-banner" role="status" className="flex items-center gap-4 p-4 sm:p-6">
      <span className={overall === "operational" ? "pulse-ring rounded-full" : "rounded-full"}>
        <Status variant={label.tone} size="lg" className="size-4" />
      </span>
      <div>
        <h2 className="text-xl font-semibold">{label.title}</h2>
        {lastCheckAt === null ? null : (
          <p className="text-sm text-muted-foreground">
            Last checked <TimestampTooltip value={lastCheckAt} />
          </p>
        )}
      </div>
    </Card>
  );
}
