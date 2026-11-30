import {
  Button,
  Dialog,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
  Input,
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@hotkey/ui";
import { ChevronDownIcon, HomeIcon, KeyIcon, UserRoundIcon } from "@hotkey/ui/icons";
import { Link, useRouter } from "@tanstack/react-router";
import { type FormEvent, type ReactNode, useState } from "react";
import { Field, signOut, submitAuth } from "./auth/auth-screen";

import { ConsoleBrand } from "./console-brand";
import type { GlyphsPresence } from "./glyphs.server";
import { describePresence } from "./glyphs-dashboard";
import type { MetricsSnapshot } from "./metrics.server";

import { serviceIcons, services } from "./service-dashboard";

export function ConsoleShell({
  role,
  children,
}: {
  role: "admin" | "viewer";
  children: ReactNode;
}) {
  return (
    <div className="grid min-h-dvh bg-background text-foreground sm:grid-cols-[13rem_minmax(0,1fr)]">
      <Sidebar className="border-b border-sidebar-border bg-sidebar sm:border-r sm:border-b-0">
        <SidebarHeader className="px-5 py-5 text-sm">
          <ConsoleBrand />
        </SidebarHeader>
        <SidebarContent>
          <nav aria-label="Console">
            <SidebarGroup>
              <SidebarMenu>
                <SidebarMenuItem>
                  <SidebarMenuButton
                    render={<Link to="/" activeOptions={{ exact: true }} />}
                    className="aria-[current=page]:bg-sidebar-accent"
                  >
                    <HomeIcon aria-hidden="true" />
                    Overview
                  </SidebarMenuButton>
                </SidebarMenuItem>
                {services.map(({ id, title }) => {
                  const Icon = serviceIcons[id];
                  return (
                    <SidebarMenuItem key={id}>
                      <SidebarMenuButton
                        render={
                          <Link
                            to="/services/$service"
                            params={{ service: id }}
                            search={{ range: "24h" }}
                            activeOptions={{ includeSearch: false }}
                          />
                        }
                        className="aria-[current=page]:bg-sidebar-accent"
                      >
                        <Icon aria-hidden="true" />
                        {title}
                      </SidebarMenuButton>
                    </SidebarMenuItem>
                  );
                })}
              </SidebarMenu>
            </SidebarGroup>
          </nav>
        </SidebarContent>
        <SidebarFooter className="border-t border-sidebar-border">
          <AccountMenu role={role} />
        </SidebarFooter>
      </Sidebar>
      <main className="mx-auto w-full max-w-7xl p-5 motion-safe:animate-[console-enter_320ms_ease-out_both] sm:p-10 lg:p-16">
        {children}
      </main>
    </div>
  );
}

export function MetricsOverview({
  metrics,
  glyphs,
}: {
  metrics: MetricsSnapshot;
  glyphs: GlyphsPresence | null;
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
    <>
      <header className="mb-8 flex flex-wrap items-end justify-between gap-4">
        <div>
          <h1 className="text-4xl font-semibold">Overview</h1>
          <p className="mt-2 text-sm text-muted-foreground">VictoriaMetrics · Storage node</p>
        </div>
        <Button variant="outline" onClick={refresh} disabled={refreshing}>
          {refreshing ? "Refreshing…" : "Refresh"}
        </Button>
      </header>
      <section
        className="border-y border-border"
        aria-label="Storage node metrics"
        aria-live="polite"
      >
        <div className="flex items-center gap-2.5 py-4 text-sm">
          <span
            aria-hidden="true"
            className={
              metrics.status === "connected"
                ? "size-2 rounded-full bg-success"
                : "size-2 rounded-full bg-warning"
            }
          />
          {metrics.status === "connected" ? "Connected" : "VictoriaMetrics unavailable"}
        </div>
        {metrics.status === "connected" ? (
          <dl className="grid grid-cols-1 border-t border-border sm:grid-cols-3">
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
          <p className="pb-5 text-sm text-muted-foreground">
            Check that VictoriaMetrics is running, then refresh.
          </p>
        )}
      </section>
      <section className="mt-8" aria-label="Services">
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Service</TableHead>
              <TableHead>State</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {services.map(({ id, title }) => (
              <TableRow key={id}>
                <TableHead scope="row">
                  <Link to="/services/$service" params={{ service: id }} search={{ range: "24h" }}>
                    {title}
                  </Link>
                </TableHead>
                <TableCell className="text-muted-foreground">
                  {id === "glyphs" && glyphs ? describePresence(glyphs) : "Unavailable"}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </section>
    </>
  );
}

function Metric({ label, value, unit }: { label: string; value: number | null; unit?: string }) {
  return (
    <div className="py-5 pr-4">
      <dt className="text-sm text-muted-foreground">{label}</dt>
      <dd className="mt-1 text-2xl font-semibold">
        {value === null
          ? "Unavailable"
          : new Intl.NumberFormat("en", { maximumFractionDigits: 1 }).format(value)}
        {unit && value !== null && <span className="text-xs text-muted-foreground"> {unit}</span>}
      </dd>
    </div>
  );
}

function AccountMenu({ role }: { role: "admin" | "viewer" }) {
  const [passwordOpen, setPasswordOpen] = useState(false);
  const [signingOut, setSigningOut] = useState(false);
  const [error, setError] = useState(false);

  async function endSession(): Promise<void> {
    setSigningOut(true);
    setError(false);
    try {
      await signOut();
    } catch {
      setError(true);
    } finally {
      setSigningOut(false);
    }
  }

  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger
          render={
            <Button variant="ghost" className="h-auto w-full justify-start gap-2 px-2 py-2" />
          }
          disabled={signingOut}
        >
          <span className="grid size-8 shrink-0 place-items-center border border-sidebar-border bg-sidebar-accent">
            <UserRoundIcon aria-hidden="true" />
          </span>
          <span className="flex flex-1 flex-col items-start">
            <span className="font-semibold">{signingOut ? "Signing out…" : "Account"}</span>
            <span className="text-muted-foreground">
              {role === "admin" ? "Administrator" : "Viewer"}
            </span>
          </span>
          <ChevronDownIcon aria-hidden="true" />
        </DropdownMenuTrigger>
        <DropdownMenuContent side="top" className="min-w-40">
          <DropdownMenuGroup>
            <DropdownMenuLabel>Session</DropdownMenuLabel>
            <DropdownMenuItem onClick={() => setPasswordOpen(true)}>
              <KeyIcon aria-hidden="true" />
              Change password
            </DropdownMenuItem>
            <DropdownMenuSeparator />
            <DropdownMenuItem variant="destructive" onClick={endSession}>
              Sign out
            </DropdownMenuItem>
          </DropdownMenuGroup>
        </DropdownMenuContent>
      </DropdownMenu>
      {error && (
        <p role="alert" className="px-2 text-xs text-destructive">
          Sign-out failed. Try again.
        </p>
      )}
      {passwordOpen && (
        <Dialog open={passwordOpen} title="Change password" onClose={() => setPasswordOpen(false)}>
          <div className="max-w-sm p-4">
            <PasswordForm />
          </div>
        </Dialog>
      )}
    </>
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
