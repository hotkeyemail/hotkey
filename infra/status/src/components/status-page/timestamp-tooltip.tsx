import { Tooltip, TooltipContent, TooltipTrigger } from "@hotkey/ui";
import type { ReactNode } from "react";
import { formatInstant } from "./helpers/format";

const relative = new Intl.RelativeTimeFormat("en", { numeric: "auto" });
const CLOCK_FORMAT: Intl.DateTimeFormatOptions = {
  month: "short",
  day: "2-digit",
  year: "numeric",
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
  hourCycle: "h23",
};

const local = new Intl.DateTimeFormat("en-US", CLOCK_FORMAT);
const utc = new Intl.DateTimeFormat("en-US", { ...CLOCK_FORMAT, timeZone: "UTC" });

function clockText(formatter: Intl.DateTimeFormat, value: string): string {
  return formatter.format(new Date(value)).replace(/, (\d\d:)/, " $1");
}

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

function RelativeTime({ value }: { value: string }) {
  return relativeTime(value);
}

export function TimestampTooltip({
  value,
  children,
  className = "underline decoration-dotted underline-offset-4",
}: {
  value: string;
  children?: ReactNode;
  className?: string;
}) {
  return (
    <Tooltip>
      <TooltipTrigger render={<button type="button" className={`cursor-default ${className}`} />}>
        <time dateTime={value}>{children ?? formatInstant(value)}</time>
      </TooltipTrigger>
      <TooltipContent
        arrow={false}
        className="block w-max min-w-72 max-w-none border border-border bg-card p-3 text-sm whitespace-nowrap text-card-foreground shadow-md"
      >
        <dl className="grid grid-cols-[auto_1fr] gap-x-6 gap-y-1">
          <dt className="text-muted-foreground">
            {Intl.DateTimeFormat().resolvedOptions().timeZone}
          </dt>
          <dd className="text-right tabular-nums">{clockText(local, value)}</dd>
          <dt className="text-muted-foreground">UTC</dt>
          <dd className="text-right tabular-nums">{clockText(utc, value)}</dd>
          <dt className="text-muted-foreground">Relative</dt>
          <dd className="text-right">
            <RelativeTime value={value} />
          </dd>
        </dl>
      </TooltipContent>
    </Tooltip>
  );
}
