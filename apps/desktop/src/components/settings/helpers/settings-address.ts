import { type ListAddress, listAddressFromParams } from "../../../lib/current-view";
import { type Section, sections } from "../sections";

/** The parts of the address only Settings reads. The account it shows is the shell's. */
export type SettingsSearch = {
  section?: Section;
  /**
   * The list Settings was opened from. Absent when it was opened from another screen, which
   * leaves to the Inbox of what the sidebar lists.
   */
  returnTo?: ListAddress;
};

/** Reads the Settings address from untrusted URL state. */
export function settingsSearchFromParams(search: {
  returnTo?: unknown;
  section?: unknown;
}): SettingsSearch {
  const { returnTo, section } = search;
  return {
    section: sections.find((item) => item.id === section)?.id ?? "general",
    returnTo:
      typeof returnTo === "object" && returnTo !== null
        ? listAddressFromParams({ ...returnTo })
        : undefined,
  };
}

/**
 * The address of Settings opened from the screen at `from`. It names an account only if that
 * screen's address did. Opening Settings again from inside it keeps the list to return to, and
 * a screen that is not a list has none.
 */
export function settingsOpenedFrom(
  from: { pathname: string; search: object },
  shown: { section?: Section; account?: number } = {},
): SettingsSearch & { account?: number } {
  const address = listAddressFromParams({ ...from.search });
  return { account: address.account, returnTo: listToReturnTo(from, address), ...shown };
}

function listToReturnTo(
  { pathname, search }: { pathname: string; search: object },
  address: ListAddress,
): ListAddress | undefined {
  switch (pathname) {
    case "/":
      return address;
    case "/settings":
      return settingsSearchFromParams({ ...search }).returnTo;
    default:
      return undefined;
  }
}
