import type { CSSProperties } from "react";

export interface MetricChartProps {
  label: string;
  period: string;
  points: readonly { label: string; value: number }[];
}

const formatCount = new Intl.NumberFormat("en");

export function MetricChart({ label, period, points }: MetricChartProps) {
  const scale = Math.max(1, ...points.map(({ value }) => value));
  return (
    <figure className="border border-border bg-card p-4 text-card-foreground sm:p-5">
      <figcaption className="flex flex-wrap items-baseline justify-between gap-2">
        <h2 className="text-base font-semibold">{label}</h2>
        <span className="text-xs text-muted-foreground">{period}</span>
      </figcaption>
      <div
        aria-hidden="true"
        className="mt-4 grid grid-cols-[auto_1fr] gap-3"
        style={{ "--chart-columns": points.length } as CSSProperties}
      >
        <div className="flex h-36 flex-col justify-between text-right text-xs text-muted-foreground">
          <span>{formatCount.format(scale)}</span>
          <span>0</span>
        </div>
        <div className="grid h-36 grid-cols-[repeat(var(--chart-columns),minmax(0,1fr))] items-end gap-2 border-y border-border sm:gap-4">
          {points.map(({ label: pointLabel, value }) => (
            <div
              key={pointLabel}
              title={`${pointLabel}: ${formatCount.format(value)}`}
              className="origin-bottom bg-chart-2 motion-safe:animate-[console-chart-rise_420ms_ease-out_both]"
              style={{ height: `${(value / scale) * 100}%` }}
            />
          ))}
        </div>
        <div />
        <div className="grid grid-cols-[repeat(var(--chart-columns),minmax(0,1fr))] gap-2 text-center text-xs text-muted-foreground sm:gap-4">
          {points.map(({ label: day }) => (
            <span key={day}>{day}</span>
          ))}
        </div>
      </div>
      <details className="mt-4 text-xs text-muted-foreground">
        <summary className="cursor-pointer">Daily values</summary>
        <dl className="mt-2 grid grid-cols-2 gap-2 sm:grid-cols-4">
          {points.map(({ label: pointLabel, value }) => (
            <div
              key={pointLabel}
              className="flex justify-between gap-2 border-b border-border py-1"
            >
              <dt>{pointLabel}</dt>
              <dd className="tabular-nums">{formatCount.format(value)}</dd>
            </div>
          ))}
        </dl>
      </details>
    </figure>
  );
}
