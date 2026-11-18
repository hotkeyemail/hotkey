import { beforeEach, expect, test } from "bun:test";
import {
  completeOnboarding,
  findSignInProvider,
  initialSignInState,
  isOnboardingComplete,
  nextStep,
  onboardingSteps,
  previousStep,
  resetOnboarding,
  type SignInState,
  signInProviders,
  signInReducer,
  stepIndexAtPath,
  stepKeyIntent,
} from "./index";

beforeEach(resetOnboarding);

test("steps run welcome to shortcuts with no neighbor beyond either end", () => {
  expect(onboardingSteps.map((step) => step.id)).toEqual([
    "welcome",
    "account",
    "appearance",
    "shortcuts",
  ]);
  expect(previousStep("welcome")).toBeNull();
  expect(nextStep("welcome")?.id).toBe("account");
  expect(previousStep("shortcuts")?.id).toBe("appearance");
  expect(nextStep("shortcuts")).toBeNull();
});

test("steps are found by path, with or without a trailing slash", () => {
  expect(stepIndexAtPath("/onboarding")).toBe(0);
  expect(stepIndexAtPath("/onboarding/")).toBe(0);
  expect(stepIndexAtPath("/onboarding/appearance")).toBe(2);
  expect(stepIndexAtPath("/onboardingish")).toBe(-1);
  expect(stepIndexAtPath("/settings")).toBe(-1);
});

const plainKey = {
  metaKey: false,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  defaultPrevented: false,
};

test("Enter continues and Escape goes back", () => {
  expect(stepKeyIntent({ ...plainKey, key: "Enter" }, false)).toBe("continue");
  expect(stepKeyIntent({ ...plainKey, key: "Escape" }, false)).toBe("back");
  expect(stepKeyIntent({ ...plainKey, key: "Escape" }, true)).toBe("back");
});

test("Enter is left to a focused control that handles it itself", () => {
  expect(stepKeyIntent({ ...plainKey, key: "Enter" }, true)).toBeNull();
});

test("modified, handled and unrelated keys never navigate", () => {
  expect(stepKeyIntent({ ...plainKey, key: "Enter", metaKey: true }, false)).toBeNull();
  expect(stepKeyIntent({ ...plainKey, key: "Escape", shiftKey: true }, false)).toBeNull();
  expect(stepKeyIntent({ ...plainKey, key: "Enter", defaultPrevented: true }, false)).toBeNull();
  expect(stepKeyIntent({ ...plainKey, key: "a" }, false)).toBeNull();
});

test("completion is remembered until reset", () => {
  expect(isOnboardingComplete()).toBe(false);
  completeOnboarding();
  expect(isOnboardingComplete()).toBe(true);
  resetOnboarding();
  expect(isOnboardingComplete()).toBe(false);
});

test("a browser provider starts signing in immediately and connects after every step", () => {
  const gmail = findSignInProvider("gmail");
  let state = signInReducer(initialSignInState, { type: "select", provider: "gmail" });
  expect(state).toEqual({ phase: "signing-in", provider: "gmail", completedSteps: 0 });

  for (let step = 1; step < gmail.steps.length; step += 1) {
    state = signInReducer(state, { type: "step-finished" });
    expect(state).toEqual({ phase: "signing-in", provider: "gmail", completedSteps: step });
  }
  state = signInReducer(state, { type: "step-finished" });
  expect(state).toEqual({ phase: "connected", provider: "gmail" });
});

test("IMAP asks for details before signing in", () => {
  let state = signInReducer(initialSignInState, { type: "select", provider: "imap" });
  expect(state).toEqual({ phase: "entering-details", provider: "imap" });
  state = signInReducer(state, { type: "submit-details" });
  expect(state).toEqual({ phase: "signing-in", provider: "imap", completedSteps: 0 });
});

test("cancelling returns to the provider list and later timers are ignored", () => {
  let state = signInReducer(initialSignInState, { type: "select", provider: "outlook" });
  state = signInReducer(state, { type: "cancel" });
  expect(state).toEqual(initialSignInState);

  // A step timer that fires after cancelling must not resurrect the sign-in.
  state = signInReducer(state, { type: "step-finished" });
  expect(state).toEqual(initialSignInState);
});

test("a connected account cannot be cancelled or reselected by stray events", () => {
  const connected: SignInState = { phase: "connected", provider: "gmail" };
  expect(signInReducer(connected, { type: "cancel" })).toBe(connected);
  expect(signInReducer(connected, { type: "select", provider: "imap" })).toBe(connected);
});

test("every provider ends by saving credentials to the OS credential store", () => {
  for (const provider of signInProviders) {
    expect(provider.steps.at(-1)).toContain("Keychain");
  }
});
