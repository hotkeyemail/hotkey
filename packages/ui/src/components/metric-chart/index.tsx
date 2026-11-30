import { Bar, BarChart, CartesianGrid, XAxis, YAxis } from "recharts";
import { ChartContainer, ChartTooltip, ChartTooltipContent } from "../chart";

export interface MetricChartProps {
  label: string;
  period: string;
  points: readonly { label: string; value: number }[];
}

const formatCount = new Intl.NumberFormat("en");

export function MetricChart({ label, period, points }: MetricChartProps) {
  return (
    <figure className="border border-border bg-card p-4 text-card-foreground sm:p-5">
      <figcaption className="flex flex-wrap items-baseline justify-between gap-2">
        <h2 className="text-base font-semibold">{label}</h2>
        <span className="text-xs text-muted-foreground">{period}</span>
      </figcaption>
      <ChartContainer config={{ value: { label } }} className="mt-4 h-52 w-full">
        <BarChart accessibilityLayer aria-label={label} data={[...points]}>
          <CartesianGrid vertical={false} stroke="var(--border)" />
          <XAxis dataKey="label" axisLine={false} tickLine={false} tickMargin={8} />
          <YAxis
            axisLine={false}
            tickLine={false}
            tickFormatter={(value: number) => formatCount.format(value)}
          />
          <ChartTooltip content={<ChartTooltipContent />} />
          <Bar dataKey="value" fill="var(--chart-2)" maxBarSize={56} isAnimationActive={false} />
        </BarChart>
      </ChartContainer>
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
