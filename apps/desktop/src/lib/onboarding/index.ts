/**
 * First-run flow definition and the sign-in state machine.
 *
 * Nothing here talks to a provider: the account step runs Rust's sign-in and
 * reports its outcome as events. The completion flag covers the handoff in the
 * current session. On a new launch, the app route checks for a saved Rust account.
 */

export type OnboardingStepId = "welcome" | "account" | "appearance" | "shortcuts";

export const onboardingSteps = [
  { id: "welcome", path: "/onboarding" },
  { id: "account", path: "/onboarding/account" },
  { id: "appearance", path: "/onboarding/appearance" },
  { id: "shortcuts", path: "/onboarding/shortcuts" },
] as const;

export type OnboardingStep = (typeof onboardingSteps)[number];

/** Index of the step shown at `pathname`, ignoring a trailing slash; -1 if none. */
export function stepIndexAtPath(pathname: string): number {
  const withoutTrailingSlash = (path: string) => path.replace(/\/$/, "");
  return onboardingSteps.findIndex(
    (step) => withoutTrailingSlash(step.path) === withoutTrailingSlash(pathname),
  );
}

export function stepPosition(id: OnboardingStepId): number {
  return onboardingSteps.findIndex((step) => step.id === id);
}

export function previousStep(id: OnboardingStepId): OnboardingStep | null {
  return onboardingSteps[stepPosition(id) - 1] ?? null;
}

export function nextStep(id: OnboardingStepId): OnboardingStep | null {
  return onboardingSteps[stepPosition(id) + 1] ?? null;
}

export type StepKeyIntent = "continue" | "back";

type StepKeyEvent = {
  key: string;
  metaKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  defaultPrevented: boolean;
};

/**
 * Maps a key press to a step navigation intent, so setup can be completed
 * without a pointer. Enter is left to the focused control when that control
 * already activates itself (a button, link or text field); handling it here too
 * would fire the action twice.
 */
export function stepKeyIntent(
  event: StepKeyEvent,
  focusedControlHandlesEnter: boolean,
): StepKeyIntent | null {
  const hasModifier = event.metaKey || event.ctrlKey || event.altKey || event.shiftKey;
  if (event.defaultPrevented || hasModifier) {
    return null;
  }
  if (event.key === "Escape") {
    return "back";
  }
  if (event.key === "Enter" && !focusedControlHandlesEnter) {
    return "continue";
  }
  return null;
}

let completed = false;

export function isOnboardingComplete(): boolean {
  return completed;
}

export function completeOnboarding(): void {
  completed = true;
}

/** Lets tests and a future "replay setup" action start the flow again. */
export function resetOnboarding(): void {
  completed = false;
}

export type SignInProviderId = "gmail" | "imap" | "outlook";

export type SignInProvider = {
  id: SignInProviderId;
  name: string;
  summary: string;
  /** Whether this build can connect the provider. Others are listed as coming. */
  available: boolean;
};

export const signInProviders: readonly SignInProvider[] = [
  {
    id: "gmail",
    name: "Gmail",
    summary: "Sign in with Google in your browser",
    available: true,
  },
  {
    id: "imap",
    name: "IMAP / SMTP",
    summary: "Not available yet",
    available: false,
  },
  {
    id: "outlook",
    name: "Outlook",
    summary: "Not available yet",
    available: false,
  },
];

export function findSignInProvider(id: SignInProviderId): SignInProvider {
  const provider = signInProviders.find((candidate) => candidate.id === id);
  if (!provider) {
    throw new Error("Unknown sign-in provider; internal invariant violated.");
  }
  return provider;
}

/**
 * `attempt` numbers each sign-in, so the outcome of an attempt the user already
 * cancelled can never be mistaken for the outcome of a newer one.
 */
export type SignInState =
  | { phase: "choosing"; lastAttempt: number }
  | { phase: "signing-in"; provider: SignInProviderId; attempt: number }
  | { phase: "connected"; provider: SignInProviderId }
  | { phase: "failed"; provider: SignInProviderId; attempt: number; message: string };

export type SignInEvent =
  | { type: "select"; provider: SignInProviderId }
  | { type: "succeeded"; attempt: number }
  | { type: "failed"; attempt: number; message: string }
  | { type: "cancel" };

export const initialSignInState: SignInState = { phase: "choosing", lastAttempt: 0 };

function lastAttemptOf(state: SignInState): number {
  switch (state.phase) {
    case "choosing":
      return state.lastAttempt;
    case "signing-in":
    case "failed":
      return state.attempt;
    case "connected":
      return 0;
  }
}

/**
 * Whether a sign-in result belongs to the attempt still on screen. A result for a cancelled or
 * superseded attempt, or one arriving after another attempt connected, is ignored.
 */
export function isCurrentAttempt(state: SignInState, attempt: number): boolean {
  return state.phase === "signing-in" && state.attempt === attempt;
}

export function signInReducer(state: SignInState, event: SignInEvent): SignInState {
  switch (event.type) {
    case "select": {
      // Choosing again after a failure is how the user retries.
      if (state.phase !== "choosing" && state.phase !== "failed") {
        return state;
      }
      if (!findSignInProvider(event.provider).available) {
        return state;
      }
      return { phase: "signing-in", provider: event.provider, attempt: lastAttemptOf(state) + 1 };
    }
    case "succeeded": {
      if (state.phase !== "signing-in" || state.attempt !== event.attempt) {
        return state;
      }
      return { phase: "connected", provider: state.provider };
    }
    case "failed": {
      if (state.phase !== "signing-in" || state.attempt !== event.attempt) {
        return state;
      }
      return {
        phase: "failed",
        provider: state.provider,
        attempt: state.attempt,
        message: event.message,
      };
    }
    case "cancel": {
      // A finished connection is not cancellable; a late result cannot undo it.
      if (state.phase === "connected" || state.phase === "choosing") {
        return state;
      }
      return { phase: "choosing", lastAttempt: state.attempt };
    }
  }
}

export { shortcutConfigForChoices } from "./shortcuts";
