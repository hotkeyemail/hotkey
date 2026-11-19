import { expect, test } from "bun:test";
import type { AccountAttention } from "../tauri/generated/bindings";
import { describeAttention, firstAccountNeedingAttention, totalAttention } from "./index";

function entry(accountId: number, overrides: Partial<AccountAttention> = {}): AccountAttention {
  return {
    accountId,
    failedOperations: 0,
    failedMessages: 0,
    uncertainMessages: 0,
    ...overrides,
  };
}

test("nothing stuck says nothing", () => {
  expect(describeAttention([])).toBe("");
  expect(totalAttention([entry(1)])).toBe(0);
  expect(firstAccountNeedingAttention([entry(1)])).toBeNull();
});

test("stuck messages are named as messages and mixed work as items", () => {
  expect(describeAttention([entry(1, { uncertainMessages: 1 })])).toBe("1 message needs attention");
  expect(
    describeAttention([entry(1, { failedMessages: 1 }), entry(2, { uncertainMessages: 2 })]),
  ).toBe("3 messages need attention");
  expect(describeAttention([entry(1, { failedOperations: 1, uncertainMessages: 1 })])).toBe(
    "2 items need attention",
  );
  expect(describeAttention([entry(1, { failedOperations: 1 })])).toBe("1 item needs attention");
});

test("the indicator opens the first account that has stuck work", () => {
  expect(firstAccountNeedingAttention([entry(1), entry(2, { failedOperations: 1 })])).toBe(2);
});
