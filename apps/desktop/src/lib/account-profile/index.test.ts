import { describe, expect, it } from "bun:test";
import type { Account, AccountStatus } from "../tauri/generated/bindings";
import {
  accountColors,
  accountIcons,
  isValidAccountName,
  movedAccountOrder,
  orderedAccounts,
} from "./index";

const appearance = (name: string) => ({ name, color: "red", icon: "provider" }) as const;

function account(id: number, name = `Account ${id}`): Account {
  return {
    id,
    label: `${id}@example.invalid`,
    providerLabel: "Gmail",
    canReadInbox: true,
    canOrganize: true,
    supportsLabels: true,
    storageIssue: null,
    appearance: appearance(name),
  };
}

describe("account appearance", () => {
  it("offers every swatch and icon Rust defines", () => {
    expect(accountColors).toHaveLength(10);
    expect(accountIcons[0]).toBe("provider");
    expect(new Set(accountIcons).size).toBe(accountIcons.length);
  });

  it("accepts trimmed names of up to forty characters without control characters", () => {
    expect(isValidAccountName("  Work  ")).toBe(true);
    expect(isValidAccountName("é".repeat(40))).toBe(true);
    expect(isValidAccountName("   ")).toBe(false);
    expect(isValidAccountName("x".repeat(41))).toBe(false);
    expect(isValidAccountName("two\nlines")).toBe(false);
  });
});

describe("orderedAccounts", () => {
  const status = (id: number, name: string) =>
    ({ id, appearance: appearance(name) }) as AccountStatus;

  it("follows the snapshot's order and appearance", () => {
    const merged = orderedAccounts(
      [account(1), account(2)],
      [status(2, "Work"), status(1, "Home")],
    );
    expect(merged.map((item) => [item.id, item.appearance.name])).toEqual([
      [2, "Work"],
      [1, "Home"],
    ]);
  });

  it("keeps an account the snapshot does not list yet, after the others", () => {
    const merged = orderedAccounts([account(1), account(2)], [status(2, "Work")]);
    expect(merged.map((item) => item.id)).toEqual([2, 1]);
  });

  it("uses the list as read before any snapshot arrives", () => {
    expect(orderedAccounts([account(3), account(1)], undefined).map((item) => item.id)).toEqual([
      3, 1,
    ]);
  });
});

describe("movedAccountOrder", () => {
  it("moves an account to a new place", () => {
    expect(movedAccountOrder([1, 2, 3], 3, 0)).toEqual([3, 1, 2]);
    expect(movedAccountOrder([1, 2, 3], 1, 2)).toEqual([2, 3, 1]);
  });

  it("clamps the place and ignores an unknown account", () => {
    expect(movedAccountOrder([1, 2, 3], 1, 99)).toEqual([2, 3, 1]);
    expect(movedAccountOrder([1, 2, 3], 9, 0)).toEqual([1, 2, 3]);
  });
});
