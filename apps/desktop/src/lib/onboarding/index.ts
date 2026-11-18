/**
 * First-run flow definition and the mocked sign-in state machine.
 *
 * Nothing here talks to a provider. `completeOnboarding` is session-only until
 * Rust owns a durable first-run preference, so the flow reappears after a restart.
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
  /** Browser-based providers need nothing from the user before starting. */
  requiresDetails: boolean;
  /** Progress lines shown while the mocked sign-in runs. */
  steps: readonly string[];
};

const KEYCHAIN_STEP = "Saving credentials to the macOS Keychain";

export const signInProviders: readonly SignInProvider[] = [
  {
    id: "gmail",
    name: "Gmail",
    summary: "Sign in with Google in your browser",
    requiresDetails: false,
    steps: ["Opening your browser", "Waiting for Google to confirm access", KEYCHAIN_STEP],
  },
  {
    id: "imap",
    name: "IMAP / SMTP",
    summary: "Any provider, with a server and password",
    requiresDetails: true,
    steps: ["Finding your mail servers", "Signing in securely", KEYCHAIN_STEP],
  },
  {
    id: "outlook",
    name: "Outlook",
    summary: "Sign in with Microsoft in your browser",
    requiresDetails: false,
    steps: ["Opening your browser", "Waiting for Microsoft to confirm access", KEYCHAIN_STEP],
  },
];

/** How long each mocked progress line takes before the next begins. */
export const SIGN_IN_STEP_MS = 1100;

export function findSignInProvider(id: SignInProviderId): SignInProvider {
  const provider = signInProviders.find((candidate) => candidate.id === id);
  if (!provider) {
    throw new Error("Unknown sign-in provider; internal invariant violated.");
  }
  return provider;
}

export type SignInState =
  | { phase: "choosing" }
  | { phase: "entering-details"; provider: SignInProviderId }
  | { phase: "signing-in"; provider: SignInProviderId; completedSteps: number }
  | { phase: "connected"; provider: SignInProviderId };

export type SignInEvent =
  | { type: "select"; provider: SignInProviderId }
  | { type: "submit-details" }
  | { type: "step-finished" }
  | { type: "cancel" };

export const initialSignInState: SignInState = { phase: "choosing" };

export function signInReducer(state: SignInState, event: SignInEvent): SignInState {
  switch (event.type) {
    case "select": {
      if (state.phase !== "choosing") {
        return state;
      }
      const provider = findSignInProvider(event.provider);
      if (provider.requiresDetails) {
        return { phase: "entering-details", provider: provider.id };
      }
      return { phase: "signing-in", provider: provider.id, completedSteps: 0 };
    }
    case "submit-details": {
      if (state.phase !== "entering-details") {
        return state;
      }
      return { phase: "signing-in", provider: state.provider, completedSteps: 0 };
    }
    case "step-finished": {
      if (state.phase !== "signing-in") {
        return state;
      }
      const completedSteps = state.completedSteps + 1;
      if (completedSteps >= findSignInProvider(state.provider).steps.length) {
        return { phase: "connected", provider: state.provider };
      }
      return { ...state, completedSteps };
    }
    case "cancel": {
      // A finished connection is not cancellable; late timers cannot undo it.
      if (state.phase === "connected") {
        return state;
      }
      return initialSignInState;
    }
  }
}
