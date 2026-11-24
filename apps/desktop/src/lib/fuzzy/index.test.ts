import { expect, test } from "bun:test";
import { matchScore, searchBy } from "./index";

test("a query finds paths by contiguous text or by scattered letters, best first", () => {
  const paths = ["Clients/Acme/Invoices", "Banking/Invoices", "Receipts", "Inventory"];

  expect(searchBy(paths, "inv", (path) => path)).toEqual([
    "Inventory",
    "Banking/Invoices",
    "Clients/Acme/Invoices",
  ]);
  expect(searchBy(paths, "cai", (path) => path)).toEqual(["Clients/Acme/Invoices"]);
  expect(searchBy(paths, "zzz", (path) => path)).toEqual([]);
  expect(searchBy(paths, "  ", (path) => path)).toEqual(paths);
  expect(matchScore("Rec", "receipts")).toBeGreaterThan(matchScore("rpt", "receipts"));
});

test("search keeps contiguous matches near the end of a long path", () => {
  const path = `${"x".repeat(1001)}z`;
  expect(matchScore("z", path)).toBe(0);
  expect(searchBy([path], "z", (item) => item)).toEqual([path]);
  expect(matchScore("missing", path)).toBe(-1);
});
