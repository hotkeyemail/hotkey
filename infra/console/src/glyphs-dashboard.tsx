import {
  Card,
  StatCard,
  Table,
  TableBody,
  TableCaption,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@hotkey/ui";
import { Link } from "@tanstack/react-router";
import { lazy, Suspense } from "react";
import type { GlyphsPresence, GlyphsReport } from "./glyphs.server";
import { type GlyphsRange, glyphsRanges } from "./glyphs-ranges";

const MetricChart = lazy(async () => ({
  default: (await import("@hotkey/ui/charts")).MetricChart,
}));

const count = new Intl.NumberFormat("en");
const percent = new Intl.NumberFormat("en", { style: "percent", maximumFractionDigits: 1 });

export function describePresence({ state, silentSeconds }: GlyphsPresence): string {
  if (state === "reporting") {
    return "Reporting";
  }
  if (state === "never" || silentSeconds === null) {
    return "No data yet";
  }
  return `Silent for ${formatDuration(silentSeconds)}`;
}

function formatDuration(seconds: number): string {
  if (seconds < 3600) {
    return `${Math.max(1, Math.round(seconds / 60))} min`;
  }
  if (seconds < 172800) {
    return `${Math.round(seconds / 3600)} h`;
  }
  return `${Math.round(seconds / 86400)} d`;
}

function formatLatency(seconds: number | null): string {
  if (seconds === null) {
    return "No data";
  }
  return seconds < 1 ? `${Math.round(seconds * 1000)} ms` : `${seconds.toFixed(2)} s`;
}

export function RangeSwitch({ service, range }: { service: string; range: GlyphsRange }) {
  return (
    <nav aria-label="Time range" className="flex border border-border text-sm">
      {(Object.keys(glyphsRanges) as GlyphsRange[]).map((option) => (
        <Link
          key={option}
          to="/services/$service"
          params={{ service }}
          search={{ range: option }}
          aria-current={option === range ? "true" : undefined}
          className="px-3 py-1.5 text-muted-foreground not-first:border-l not-first:border-border hover:bg-muted aria-[current=true]:bg-muted aria-[current=true]:text-foreground"
        >
          {option}
        </Link>
      ))}
    </nav>
  );
}

export function GlyphsDashboard({ report }: { report: GlyphsReport }) {
  return (
    <>
      <dl className="grid gap-3 sm:grid-cols-2 lg:grid-cols-5">
        <StatCard label="Requests" value={count.format(report.requests)} />
        <StatCard label="Icons served" value={count.format(report.iconsServed)} />
        <StatCard
          label="Cache hit ratio"
          value={report.cacheHitRatio === null ? "No data" : percent.format(report.cacheHitRatio)}
        />
        <StatCard
          label="Latency p95"
          value={formatLatency(report.latencyP95Seconds)}
          detail={`p50 ${formatLatency(report.latencyP50Seconds)}`}
        />
        <StatCard
          label="Cache entries"
          value={report.cacheEntries === null ? "No data" : count.format(report.cacheEntries)}
        />
      </dl>
      {report.points.length > 0 && (
        <div className="mt-6">
          <Suspense
            fallback={
              <p
                role="status"
                className="min-h-52 border border-border p-4 text-sm text-muted-foreground"
              >
                Loading chart…
              </p>
            }
          >
            <MetricChart
              label="Requests over time"
              period={`${glyphsRanges[report.range].label} · UTC`}
              points={report.points}
            />
          </Suspense>
        </div>
      )}
      <div className="mt-6 grid gap-6 lg:grid-cols-2">
        <CountTable caption="Request outcomes" rows={report.outcomes} heading="Outcome" />
        <CountTable caption="Cache lookups" rows={report.cache} heading="Result" />
      </div>
    </>
  );
}

function CountTable({
  caption,
  heading,
  rows,
}: {
  caption: string;
  heading: string;
  rows: readonly { label: string; value: number }[];
}) {
  return (
    <Card>
      <Table>
        <TableCaption>{caption}</TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead>{heading}</TableHead>
            <TableHead className="text-right">Requests</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {rows.map(({ label, value }) => (
            <TableRow key={label}>
              <TableHead scope="row">{label}</TableHead>
              <TableCell className="text-right tabular-nums">{count.format(value)}</TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </Card>
  );
}
