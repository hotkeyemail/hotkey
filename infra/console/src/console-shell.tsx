import {
  Button,
  Input,
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
} from "@hotkey/ui";
import { useRouter } from "@tanstack/react-router";
import { type FormEvent, useState } from "react";
import { Field, SignOutButton, submitAuth } from "./auth/auth-screen";

import type { MetricsSnapshot } from "./metrics.server";

export function ConsoleShell({
  role,
  metrics,
}: {
  role: "admin" | "viewer";
  metrics: MetricsSnapshot;
}) {
  const router = useRouter();
  const [refreshing, setRefreshing] = useState(false);

  async function refresh(): Promise<void> {
    setRefreshing(true);
    try {
      await router.invalidate();
    } finally {
      setRefreshing(false);
    }
  }
  return (
    <div className="console-layout">
      <Sidebar className="console-sidebar">
        <SidebarHeader className="px-5 py-5 text-sm font-semibold">Hotkey Console</SidebarHeader>
        <SidebarContent>
          <nav aria-label="Console">
            <SidebarGroup>
              <SidebarMenu>
                <SidebarMenuItem>
                  <SidebarMenuButton render={<a href="/" aria-current="page" />} isActive>
                    Overview
                  </SidebarMenuButton>
                </SidebarMenuItem>
              </SidebarMenu>
            </SidebarGroup>
          </nav>
        </SidebarContent>
        <SidebarFooter className="flex-row items-center justify-between">
          <span className="px-2 text-xs text-muted-foreground">
            {role === "admin" ? "Admin" : "Viewer"}
          </span>
          <SignOutButton />
        </SidebarFooter>
      </Sidebar>
      <main className="console-overview">
        <header className="console-overview-header">
          <div>
            <h1>Overview</h1>
            <p>VictoriaMetrics · Storage node</p>
          </div>
          <Button variant="outline" onClick={refresh} disabled={refreshing}>
            {refreshing ? "Refreshing…" : "Refresh"}
          </Button>
        </header>
        <section className="console-metrics" aria-label="Storage node metrics" aria-live="polite">
          <div className="console-metrics-status">
            <span data-connected={metrics.status === "connected"} />
            {metrics.status === "connected" ? "Connected" : "VictoriaMetrics unavailable"}
          </div>
          {metrics.status === "connected" ? (
            <dl className="console-metrics-grid">
              <Metric
                label="Resident memory"
                value={metrics.memoryBytes === null ? null : metrics.memoryBytes / 1024 ** 2}
                unit="MiB"
              />
              <Metric
                label="Process uptime"
                value={metrics.uptimeSeconds === null ? null : metrics.uptimeSeconds / 60}
                unit="min"
              />
              <Metric label="Rows ingested" value={metrics.rows} />
            </dl>
          ) : (
            <p className="console-metrics-empty">
              Check that VictoriaMetrics is running, then refresh.
            </p>
          )}
        </section>
        <details className="mt-8 max-w-sm border border-border p-4">
          <summary className="cursor-pointer text-sm font-medium">Change password</summary>
          <PasswordForm />
        </details>
      </main>
    </div>
  );
}

function Metric({ label, value, unit }: { label: string; value: number | null; unit?: string }) {
  return (
    <div>
      <dt>{label}</dt>
      <dd>
        {value === null
          ? "Unavailable"
          : new Intl.NumberFormat("en", { maximumFractionDigits: 1 }).format(value)}
        {unit && value !== null && <span> {unit}</span>}
      </dd>
    </div>
  );
}

function PasswordForm() {
  const [pending, setPending] = useState(false);
  const [message, setMessage] = useState("");

  async function changePassword(event: FormEvent<HTMLFormElement>): Promise<void> {
    event.preventDefault();
    if (pending) {
      return;
    }
    setPending(true);
    setMessage("");
    const form = event.currentTarget;
    try {
      const response = await submitAuth("change-password", Object.fromEntries(new FormData(form)));
      if (response.ok) {
        form.reset();
        window.location.reload();
      } else {
        setMessage("Password change failed. Check your current password and try again.");
      }
    } catch {
      setMessage("Could not reach the console. Try again.");
    } finally {
      setPending(false);
    }
  }

  return (
    <form method="post" onSubmit={changePassword} className="mt-4 space-y-4">
      <Field name="currentPassword" label="Current password">
        <Input
          id="currentPassword"
          name="currentPassword"
          autoComplete="current-password"
          type="password"
          required
        />
      </Field>
      <Field name="newPassword" label="New password">
        <Input
          id="newPassword"
          name="newPassword"
          autoComplete="new-password"
          type="password"
          minLength={16}
          maxLength={128}
          required
        />
      </Field>
      {message && (
        <p role="alert" className="text-sm text-destructive">
          {message}
        </p>
      )}
      <Button type="submit" disabled={pending}>
        Save password
      </Button>
    </form>
  );
}
