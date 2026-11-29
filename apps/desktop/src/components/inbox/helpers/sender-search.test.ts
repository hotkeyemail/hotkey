import { expect, test } from "bun:test";
import { senderSearchSuggestion } from "./sender-search";

test("a sender with a name is offered by name and searched by address", () => {
  const suggestion = senderSearchSuggestion({ name: "Ana Silva", address: "Ana@Example.test" });

  expect(suggestion?.title).toBe("Search mail from Ana Silva");
  expect(suggestion?.evidence).toBe("Ana@Example.test");
  expect(suggestion?.query).toBe("from:Ana@Example.test");
  expect(suggestion?.id).toBe("search-sender:ana@example.test");
  expect(suggestion?.icon).toBe("search");
});

test("a sender without a name is offered by address", () => {
  const suggestion = senderSearchSuggestion({ name: null, address: "ben@example.test" });

  expect(suggestion?.title).toBe("Search mail from ben@example.test");
});

test("a sender without a usable address is not offered", () => {
  expect(senderSearchSuggestion({ name: "Carla", address: "" })).toBeUndefined();
  expect(senderSearchSuggestion({ name: null, address: "two words@example.test" })).toBeUndefined();
});
