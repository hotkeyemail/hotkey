import type { MutationOptions, QueryClient } from "@tanstack/react-query";
import { describeAccountError } from "../error";
import { mailKeys } from "../mail";
import {
  type AccountAppearanceRequest_Deserialize,
  type AccountColor,
  type AccountIcon,
  type AccountStatus,
  commands,
} from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

export { accountNamed, orderedAccounts } from "./order";

/**
 * How the person sees an account: a name, a color and an icon, and the order they put
 * accounts in. Rust stores them with the account and picks the defaults of a new one; this
 * module names the choices the editor offers and applies edits to the cached snapshots.
 */

/** Exhaustive so a new swatch must be named; the interface offers them in this order. */
const colorNames: Record<AccountColor, string> = {
  red: "Red",
  blue: "Blue",
  green: "Green",
  orange: "Orange",
  purple: "Purple",
  teal: "Teal",
  pink: "Pink",
  yellow: "Yellow",
  indigo: "Indigo",
  gray: "Gray",
};

export const accountColors = Object.keys(colorNames) as AccountColor[];

export function accountColorName(color: AccountColor): string {
  return colorNames[color];
}

/** The theme token for a swatch (`--account-*` in style.css), usable as any CSS color. */
export function accountColorValue(color: AccountColor): string {
  return `var(--account-${color})`;
}

const iconNames: Record<AccountIcon, string> = {
  provider: "Provider logo",
  briefcase: "Briefcase",
  home: "Home",
  heart: "Heart",
  star: "Star",
  user: "Person",
  users: "People",
  building: "Building",
  graduation: "Graduation cap",
  shopping: "Shopping bag",
  code: "Code",
  game: "Game controller",
  music: "Music",
  camera: "Camera",
  plane: "Plane",
  car: "Car",
  book: "Book",
  coffee: "Coffee",
  rocket: "Rocket",
  shield: "Shield",
  globe: "Globe",
  wallet: "Wallet",
  gift: "Gift",
  leaf: "Leaf",
  bolt: "Spark",
};

export const accountIcons = Object.keys(iconNames) as AccountIcon[];

export function accountIconName(icon: AccountIcon): string {
  return iconNames[icon];
}

/** The longest account name Rust accepts, in characters. */
export const MAX_ACCOUNT_NAME_CHARS = 40;

/** Why a name cannot be saved, in words for the person, or `undefined` when Rust will accept it. */
export function accountNameProblem(name: string): string | undefined {
  const trimmed = name.trim();
  if (trimmed.length === 0) {
    return "Enter a name.";
  }
  if ([...trimmed].length > MAX_ACCOUNT_NAME_CHARS) {
    return `Use at most ${MAX_ACCOUNT_NAME_CHARS} characters.`;
  }
  // biome-ignore lint/suspicious/noControlCharactersInRegex: rejecting control characters is the point
  if (/[\u0000-\u001f\u007f-\u009f]/.test(trimmed)) {
    return "Remove tabs, line breaks and other control characters.";
  }
  return undefined;
}

/** What the editor may submit: a trimmed name that Rust will accept. */
export function isValidAccountName(name: string): boolean {
  return accountNameProblem(name) === undefined;
}

/** Changes the account's appearance; cached snapshots change only after Rust acknowledges it. */
export type AccountAppearanceSave = {
  accountId: number;
  appearance: AccountAppearanceRequest_Deserialize;
};

export function setAccountAppearanceMutation(
  queryClient: QueryClient,
): MutationOptions<null, Error, AccountAppearanceSave> {
  return {
    mutationFn: ({ accountId, appearance }) =>
      readCommand(commands.setAccountAppearance(accountId, appearance), describeAccountError),
    onSettled: () => queryClient.invalidateQueries({ queryKey: mailKeys.accountStatus }),
  };
}

export const accountIconSaveKey = ["accountIconSave"] as const;

/** The accounts arranged by `order`; any not named in it keep their place at the end. */
export function inOrder(
  accounts: readonly AccountStatus[],
  order: readonly number[],
): AccountStatus[] {
  const byId = new Map<number, AccountStatus[]>();
  for (const account of accounts) {
    const group = byId.get(account.id);
    if (group) {
      group.push(account);
    } else {
      byId.set(account.id, [account]);
    }
  }
  const orderedIds = new Set(order);
  return [
    ...order.flatMap((id) => byId.get(id) ?? []),
    ...accounts.filter((item) => !orderedIds.has(item.id)),
  ];
}
