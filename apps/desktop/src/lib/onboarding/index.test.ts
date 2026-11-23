import { beforeEach, expect, test } from "bun:test";
import {
  completeOnboarding,
  findSignInProvider,
  initialSignInState,
  isCurrentAttempt,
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

test("Gmail starts signing in and connects when Rust confirms", () => {
  let state = signInReducer(initialSignInState, { type: "select", provider: "gmail" });
  expect(state).toEqual({ phase: "signing-in", provider: "gmail", attempt: 1 });
  state = signInReducer(state, { type: "succeeded", attempt: 1 });
  expect(state).toEqual({ phase: "connected", provider: "gmail" });
});

test("providers this build cannot connect are listed but not selectable", () => {
  for (const provider of signInProviders.filter((candidate) => !candidate.available)) {
    expect(signInReducer(initialSignInState, { type: "select", provider: provider.id })).toBe(
      initialSignInState,
    );
  }
  expect(findSignInProvider("gmail").available).toBe(true);
});

test("a failed sign-in shows its message and can be retried as a new attempt", () => {
  let state = signInReducer(initialSignInState, { type: "select", provider: "gmail" });
  state = signInReducer(state, { type: "failed", attempt: 1, message: "Sign-in was declined." });
  expect(state).toEqual({
    phase: "failed",
    provider: "gmail",
    attempt: 1,
    message: "Sign-in was declined.",
  });
  state = signInReducer(state, { type: "select", provider: "gmail" });
  expect(state).toEqual({ phase: "signing-in", provider: "gmail", attempt: 2 });
});

test("the outcome of a cancelled attempt never affects a newer one", () => {
  let state = signInReducer(initialSignInState, { type: "select", provider: "gmail" });
  state = signInReducer(state, { type: "cancel" });
  expect(state).toEqual({ phase: "choosing", lastAttempt: 1 });

  state = signInReducer(state, { type: "select", provider: "gmail" });
  expect(state).toEqual({ phase: "signing-in", provider: "gmail", attempt: 2 });

  // Rust reports the first attempt as cancelled after the second one started.
  state = signInReducer(state, { type: "failed", attempt: 1, message: "Sign-in was cancelled." });
  expect(state).toEqual({ phase: "signing-in", provider: "gmail", attempt: 2 });
  state = signInReducer(state, { type: "succeeded", attempt: 1 });
  expect(state).toEqual({ phase: "signing-in", provider: "gmail", attempt: 2 });
});

test("a connected account cannot be cancelled or reselected by stray events", () => {
  const connected: SignInState = { phase: "connected", provider: "gmail" };
  expect(signInReducer(connected, { type: "cancel" })).toBe(connected);
  expect(signInReducer(connected, { type: "select", provider: "gmail" })).toBe(connected);
  expect(signInReducer(connected, { type: "failed", attempt: 1, message: "late" })).toBe(connected);
});

test("only the attempt still signing in may name its account", () => {
  const first = signInReducer(initialSignInState, { type: "select", provider: "gmail" });
  expect(isCurrentAttempt(first, 1)).toBe(true);
  const cancelled = signInReducer(first, { type: "cancel" });
  expect(isCurrentAttempt(cancelled, 1)).toBe(false);
  // An earlier success arriving after a newer attempt connected belongs to neither.
  const second = signInReducer(cancelled, { type: "select", provider: "gmail" });
  const connected = signInReducer(second, { type: "succeeded", attempt: 2 });
  expect(isCurrentAttempt(connected, 1)).toBe(false);
  expect(isCurrentAttempt(connected, 2)).toBe(false);
});
