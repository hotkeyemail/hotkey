import { expect, test } from "bun:test";
import { hostOf } from "./index";

test("a link is named by its host, or generically when it cannot be read", () => {
  expect(hostOf("https://accounts.example.com/verify?t=1")).toBe("accounts.example.com");
  expect(hostOf("not a link")).toBe("the link");
});
