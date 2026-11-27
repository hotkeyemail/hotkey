import { describe, expect, test } from "bun:test";
import { composerPlacement, viewSignature } from "./placement";

const inbox = { pathname: "/", search: { account: 1, mailbox: 4 } };
const home = viewSignature(inbox);

describe("composer placement", () => {
  test("replaces the list only in the view the reply started from", () => {
    expect(composerPlacement(true, home, inbox)).toBe("reply");
    expect(
      composerPlacement(true, home, { pathname: "/", search: { mailbox: 4, account: 1 } }),
    ).toBe("reply");
    expect(composerPlacement(true, home, { pathname: "/", search: { account: 1 } })).toBeNull();
    expect(composerPlacement(true, home, { pathname: "/settings", search: {} })).toBeNull();
  });

  test("ignores the one-time alert thread and absent values", () => {
    expect(
      viewSignature({ pathname: "/", search: { account: 1, mailbox: 4, thread: 9, q: undefined } }),
    ).toBe(home);
  });

  test("shows any open message beside the drafts list", () => {
    const drafts = { pathname: "/drafts", search: { account: 1 } };
    expect(composerPlacement(true, null, drafts)).toBe("drafts");
    expect(composerPlacement(true, home, drafts)).toBe("drafts");
  });

  test("keeps a new message parked away from drafts and shows nothing when closed", () => {
    expect(composerPlacement(true, null, inbox)).toBeNull();
    expect(composerPlacement(false, home, inbox)).toBeNull();
  });
});
