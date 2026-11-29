import { expect, test } from "bun:test";
import { createSuggestionStore, type RegisteredSuggestion } from "./index";

function suggestion(overrides: Partial<RegisteredSuggestion> = {}): RegisteredSuggestion {
  return {
    id: "verification-code:482913",
    title: "Copy OTP code 482913",
    evidence: "Your code is 482913",
    confidence: 90,
    keywords: ["code"],
    run: async () => "Copied the OTP code",
    ...overrides,
  };
}

function counting(store: ReturnType<typeof createSuggestionStore>) {
  let notified = 0;
  store.subscribe(() => {
    notified += 1;
  });
  return () => notified;
}

test("registering the same suggestions again keeps the snapshot and tells nobody", () => {
  const store = createSuggestionStore();
  store.register([suggestion()]);
  const before = store.snapshot();
  const notified = counting(store);

  store.register([suggestion({ run: async () => "again" })]);

  expect(store.snapshot()).toBe(before);
  expect(notified()).toBe(0);
});

test("changed suggestion metadata is published", () => {
  for (const change of [
    { evidence: "Another excerpt" },
    { confidence: 65 },
    { title: "Copy OTP code 111111" },
    { keywords: ["otp"] },
    { icon: "draft" as const },
  ]) {
    const store = createSuggestionStore();
    store.register([suggestion()]);
    const notified = counting(store);

    store.register([suggestion(change)]);

    expect(notified()).toBe(1);
    expect(store.snapshot()[0]).toMatchObject(change);
  }
});

test("the snapshot never carries the action that runs", () => {
  const store = createSuggestionStore();
  store.register([suggestion()]);

  expect("run" in (store.snapshot()[0] ?? {})).toBe(false);
});

test("cleaning up empties the list and tells the palette", () => {
  const store = createSuggestionStore();
  const cleanup = store.register([suggestion()]);
  const notified = counting(store);

  cleanup();

  expect(store.snapshot()).toEqual([]);
  expect(notified()).toBe(1);
  expect(store.run("verification-code:482913")).toBeUndefined();
});

test("a cleanup from an older registration leaves the newer one alone", () => {
  const store = createSuggestionStore();
  const olderCleanup = store.register([suggestion()]);
  store.register([suggestion({ id: "verification-code:111111", title: "Copy OTP code 111111" })]);

  olderCleanup();

  expect(store.snapshot().map((item) => item.id)).toEqual(["verification-code:111111"]);
});

test("choosing a suggestion runs the latest registered action", async () => {
  const store = createSuggestionStore();
  store.register([suggestion({ run: async () => "first" })]);
  store.register([suggestion({ run: async () => "second" })]);

  expect(await store.run("verification-code:482913")).toBe("second");
  expect(store.run("missing")).toBeUndefined();
});

test("a listener stops hearing after it unsubscribes", () => {
  const store = createSuggestionStore();
  let heard = 0;
  const unsubscribe = store.subscribe(() => {
    heard += 1;
  });
  unsubscribe();

  store.register([suggestion()]);

  expect(heard).toBe(0);
});

test("action boosts and boosted rows are published, change the snapshot and clear with the registration", () => {
  const store = createSuggestionStore();
  const notified = counting(store);
  const release = store.register([suggestion({ boost: 300 })], { remind: 14 });
  expect(store.snapshot()[0]?.boost).toBe(300);
  expect(store.actionBoosts()).toEqual({ remind: 14 });
  store.register([suggestion({ boost: 300 })], { remind: 14 });
  expect(notified()).toBe(1);
  store.register([suggestion({ boost: 300 })], { forward: 30 });
  expect(notified()).toBe(2);
  release();
  expect(store.actionBoosts()).toEqual({ forward: 30 });
  const second = store.register([suggestion()], { forward: 30 });
  second();
  expect(store.actionBoosts()).toEqual({});
});

test("the working flag is published with the registration and cleared with it", () => {
  const store = createSuggestionStore();
  const notified = counting(store);
  store.register([], {}, true);
  expect(store.working()).toBe(true);
  expect(notified()).toBe(1);
  const release = store.register([], {}, true);
  expect(notified()).toBe(1);
  release();
  expect(store.working()).toBe(false);
});
