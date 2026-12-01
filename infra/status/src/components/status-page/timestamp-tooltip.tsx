import { Tooltip, TooltipContent, TooltipTrigger } from "@hotkey/ui";
import { formatInstant } from "./helpers/format";

const relative = new Intl.RelativeTimeFormat("en", { numeric: "auto" });
const local = new Intl.DateTimeFormat("en", { dateStyle: "medium", timeStyle: "medium" });
const utc = new Intl.DateTimeFormat("en", {
  timeZone: "UTC",
  dateStyle: "medium",
  timeStyle: "medium",
});

function relativeTime(value: string): string {
  const seconds = Math.round((Date.parse(value) - Date.now()) / 1000);
  const minutes = Math.round(seconds / 60);
  if (Math.abs(seconds) < 60) {
    return relative.format(seconds, "second");
  }
  return Math.abs(minutes) < 60
    ? relative.format(minutes, "minute")
    : relative.format(Math.round(minutes / 60), "hour");
}

export function TimestampTooltip({ value }: { value: string }) {
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <time
            dateTime={value}
            className="cursor-default underline decoration-dotted underline-offset-4"
          />
        }
      >
        {formatInstant(value)}
      </TooltipTrigger>
      <TooltipContent
        arrow={false}
        className="block min-w-72 border border-border bg-card p-3 text-sm text-card-foreground shadow-md"
      >
        <dl className="grid grid-cols-[auto_1fr] gap-x-6 gap-y-1">
          <dt className="text-muted-foreground">
            {Intl.DateTimeFormat().resolvedOptions().timeZone}
          </dt>
          <dd className="text-right tabular-nums">{local.format(new Date(value))}</dd>
          <dt className="text-muted-foreground">UTC</dt>
          <dd className="text-right tabular-nums">{utc.format(new Date(value))}</dd>
          <dt className="text-muted-foreground">Relative</dt>
          <dd className="text-right">{relativeTime(value)}</dd>
        </dl>
      </TooltipContent>
    </Tooltip>
  );
}
