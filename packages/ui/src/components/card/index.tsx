import type * as React from "react";
import { cn } from "../../lib";

export function Card({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="card"
      className={cn("border border-border bg-card p-4 text-card-foreground sm:p-5", className)}
      {...props}
    />
  );
}

export interface StatCardProps extends Omit<React.ComponentProps<"div">, "children"> {
  label: React.ReactNode;
  value: React.ReactNode;
  detail?: React.ReactNode;
}

export function StatCard({ label, value, detail, className, ...props }: StatCardProps) {
  return (
    <div
      data-slot="stat-card"
      className={cn("border border-border bg-card px-4 py-5 text-card-foreground", className)}
      {...props}
    >
      <dt className="text-sm text-muted-foreground">{label}</dt>
      <dd className="mt-1 text-2xl font-semibold tabular-nums">{value}</dd>
      {detail ? <dd className="mt-1 text-xs text-muted-foreground">{detail}</dd> : null}
    </div>
  );
}
