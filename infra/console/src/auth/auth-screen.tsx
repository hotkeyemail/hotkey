import { Button, Input, Label } from "@hotkey/ui";
import { type FormEvent, type ReactNode, useState } from "react";
import { ConsoleBrand } from "../console-brand";
import { AsciiBackground } from "./ascii-background";

type AuthStep = "credentials" | "enroll" | "confirm-enrollment" | "challenge" | "backup";

interface Setup {
  secret: string;
  backupCodes: string[];
}

export async function submitAuth(
  action: string,
  body: Record<string, unknown> = {},
): Promise<Response> {
  return fetch(`/api/auth/${action}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
}

export function AuthScreen({ enroll }: { enroll: boolean }) {
  const [step, setStep] = useState<AuthStep>(enroll ? "enroll" : "credentials");
  const [setup, setSetup] = useState<Setup>();
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");

  const title = {
    credentials: "Sign in",
    enroll: "Set up two-factor authentication",
    "confirm-enrollment": "Verify your authenticator",
    challenge: "Verify your sign-in",
    backup: "Use a recovery code",
  }[step];

  async function submit(event: FormEvent<HTMLFormElement>): Promise<void> {
    event.preventDefault();
    if (pending) {
      return;
    }
    setError("");
    setPending(true);
    const form = event.currentTarget;
    const fields = Object.fromEntries(new FormData(form));
    try {
      if (step === "credentials") {
        const response = await submitAuth("sign-in/email", { ...fields, rememberMe: false });
        if (!response.ok) {
          setError("Sign-in failed. Check your credentials and try again.");
          return;
        }
        form.reset();
        const result = await response.json();
        if (result.twoFactorRedirect === true) {
          setStep("challenge");
        } else {
          window.location.reload();
        }
        return;
      }
      if (step === "enroll") {
        const response = await submitAuth("two-factor/enable", fields);
        if (!response.ok) {
          setError("Setup could not start. Check your password and try again.");
          return;
        }
        const result = await response.json();
        const secret = new URL(result.totpURI).searchParams.get("secret");
        if (!secret || !Array.isArray(result.backupCodes)) {
          throw new Error("Invalid setup response");
        }
        setSetup({ secret, backupCodes: result.backupCodes });
        setStep("confirm-enrollment");
        form.reset();
        return;
      }

      const action = step === "backup" ? "two-factor/verify-backup-code" : "two-factor/verify-totp";
      const response = await submitAuth(action, fields);
      if (!response.ok) {
        setError("The code could not be verified. Check it or restart sign-in.");
        return;
      }
      if (step === "confirm-enrollment") {
        await signOut();
        return;
      }
      window.location.reload();
    } catch {
      setError("Could not reach the console. Try again.");
    } finally {
      setPending(false);
    }
  }

  function changeStep(next: AuthStep): void {
    setError("");
    setStep(next);
  }

  return (
    <main className="grid min-h-dvh bg-background text-foreground md:grid-cols-[minmax(0,1fr)_minmax(23rem,0.72fr)]">
      <AsciiBackground />
      <section className="m-auto w-[min(100%-3rem,25rem)] py-12 motion-safe:animate-[console-enter_350ms_ease-out_both] [&_[data-slot=input]]:min-h-10 [&_[data-slot=button]]:min-h-10">
        <div className="mb-5 text-sm">
          <ConsoleBrand />
        </div>
        <h1 className="mb-7 text-2xl font-semibold">{title}</h1>
        {step === "confirm-enrollment" && setup && (
          <div className="mb-5 space-y-3 text-sm">
            <p>Add a time-based entry in your authenticator and enter this setup key.</p>
            <code className="block break-all border border-border bg-muted p-2">
              {setup.secret}
            </code>
            <p>Save these one-time recovery codes before continuing.</p>
            <ul
              aria-label="Recovery codes"
              className="grid grid-cols-2 gap-1 border border-border bg-muted p-2 font-mono text-xs"
            >
              {setup.backupCodes.map((code) => (
                <li key={code}>{code}</li>
              ))}
            </ul>
          </div>
        )}
        <form key={step} method="post" onSubmit={submit} className="space-y-4">
          {step === "credentials" && (
            <Field name="email" label="Email">
              <Input id="email" name="email" type="email" autoComplete="username" required />
            </Field>
          )}
          {step === "credentials" || step === "enroll" ? (
            <Field name="password" label="Password">
              <Input
                id="password"
                name="password"
                type="password"
                autoComplete="current-password"
                required
              />
            </Field>
          ) : (
            <Field name="code" label={step === "backup" ? "Recovery code" : "Authenticator code"}>
              <Input
                id="code"
                name="code"
                inputMode={step === "backup" ? "text" : "numeric"}
                autoComplete="one-time-code"
                pattern={step === "backup" ? undefined : "[0-9]{6}"}
                required
              />
            </Field>
          )}
          {error && (
            <p role="alert" className="text-sm text-destructive">
              {error}
            </p>
          )}
          <Button type="submit" disabled={pending} className="w-full">
            {step === "credentials"
              ? "Sign in"
              : step === "enroll"
                ? "Set up authenticator"
                : "Verify code"}
          </Button>
        </form>
        {(step === "challenge" || step === "backup") && (
          <div className="mt-3 flex flex-wrap gap-1">
            <Button
              variant="ghost"
              disabled={pending}
              onClick={() => changeStep(step === "challenge" ? "backup" : "challenge")}
            >
              {step === "challenge" ? "Use a recovery code" : "Use authenticator"}
            </Button>
            <Button variant="ghost" disabled={pending} onClick={() => changeStep("credentials")}>
              Restart sign-in
            </Button>
          </div>
        )}
        {step === "enroll" && <SignOutButton />}
      </section>
    </main>
  );
}

export function Field({
  name,
  label,
  children,
}: {
  name: string;
  label: string;
  children: ReactNode;
}) {
  return (
    <div className="space-y-1.5">
      <Label htmlFor={name}>{label}</Label>
      {children}
    </div>
  );
}

export async function signOut(): Promise<void> {
  const response = await submitAuth("sign-out");
  if (!response.ok) {
    throw new Error("Sign-out failed");
  }
  window.location.reload();
}

export function SignOutButton() {
  const [error, setError] = useState(false);
  const [pending, setPending] = useState(false);

  async function submit(): Promise<void> {
    setPending(true);
    setError(false);
    try {
      await signOut();
    } catch {
      setError(true);
    } finally {
      setPending(false);
    }
  }

  return (
    <div>
      <Button variant="ghost" onClick={submit} disabled={pending}>
        Sign out
      </Button>
      {error && (
        <p role="alert" className="text-sm text-destructive">
          Sign-out failed. Try again.
        </p>
      )}
    </div>
  );
}
