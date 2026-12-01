import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@hotkey/ui";
import { ChevronDownIcon } from "@hotkey/ui/icons";
import type { LatencySummary } from "../../status/types";
import { formatLatency, LATENCY_LABELS } from "./helpers/latency";

export function ResponseTime({ latency }: { latency: readonly LatencySummary[] }) {
  const recent = latency[0];
  if (recent === undefined || latency.every((entry) => entry.p50Ms === null)) {
    return null;
  }
  return (
    <Collapsible>
      <CollapsibleTrigger className="group flex w-full items-center justify-between gap-4 text-sm text-muted-foreground hover:text-foreground">
        <span className="flex items-center gap-1.5">
          <ChevronDownIcon aria-hidden="true" className="chevron size-4" />
          Response time
        </span>
        <span className="tabular-nums">
          p50 {formatLatency(recent.p50Ms)} · p95 {formatLatency(recent.p95Ms)}
        </span>
      </CollapsibleTrigger>
      <CollapsibleContent>
        <Table className="mt-3 text-sm">
          <TableHeader>
            <TableRow>
              <TableHead>Period</TableHead>
              <TableHead className="text-right">p50</TableHead>
              <TableHead className="text-right">p95</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {latency.map((entry) => (
              <TableRow key={entry.window}>
                <TableCell>{LATENCY_LABELS[entry.window]}</TableCell>
                <TableCell className="text-right tabular-nums">
                  {formatLatency(entry.p50Ms)}
                </TableCell>
                <TableCell className="text-right tabular-nums">
                  {formatLatency(entry.p95Ms)}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
        <p className="mt-2 text-xs text-muted-foreground">
          Hourly percentiles, averaged and weighted by the number of checks.
        </p>
      </CollapsibleContent>
    </Collapsible>
  );
}
