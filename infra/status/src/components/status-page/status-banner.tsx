import { Card, Status } from "@hotkey/ui";
import type { OverallStatus } from "../../status/types";
import { formatInstant } from "./helpers/format";
import { OVERALL_LABELS } from "./helpers/labels";

export function StatusBanner({
  overall,
  lastCheckAt,
}: {
  overall: OverallStatus;
  lastCheckAt: string | null;
}) {
  const label = OVERALL_LABELS[overall];
  return (
    <Card data-slot="status-banner" role="status" className="flex items-center gap-3">
      <Status variant={label.tone} size="lg" />
      <div>
        <h2 className="text-base font-semibold">{label.title}</h2>
        {lastCheckAt === null ? null : (
          <p className="text-xs text-muted-foreground">Last checked {formatInstant(lastCheckAt)}</p>
        )}
      </div>
    </Card>
  );
}
