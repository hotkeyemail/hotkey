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
import { type FormEvent, useState } from "react";
import { Field, SignOutButton, submitAuth } from "./auth/auth-screen";

export function ConsoleShell({ role }: { role: "admin" | "viewer" }) {
  return (
    <div className="min-h-dvh sm:grid sm:grid-cols-[13rem_1fr]">
      <Sidebar className="border-b border-sidebar-border bg-sidebar sm:border-r sm:border-b-0">
        <SidebarHeader className="px-4 py-4 text-sm font-semibold">Hotkey Console</SidebarHeader>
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
      <main className="px-5 py-6 sm:px-8">
        <h1 className="text-xl font-semibold">Overview</h1>
        <p className="mt-2 text-sm text-muted-foreground">
          Service metrics will appear here when connected.
        </p>
        <details className="mt-8 max-w-sm border border-border p-4">
          <summary className="cursor-pointer text-sm font-medium">Change password</summary>
          <PasswordForm />
        </details>
      </main>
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
