import { type QueryClient, queryOptions, useMutation, useQueryClient } from "@tanstack/react-query";
import { describeAccountError, describeCommandError } from "../error";
import { mailKeys } from "../mail";
import {
  type AccountAppearance,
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

/** What the editor may submit: a trimmed name that Rust will accept. */
export function isValidAccountName(name: string): boolean {
  const trimmed = name.trim();
  return (
    trimmed.length > 0 &&
    [...trimmed].length <= MAX_ACCOUNT_NAME_CHARS &&
    // biome-ignore lint/suspicious/noControlCharactersInRegex: rejecting control characters is the point
    !/[\u0000-\u001f\u007f-\u009f]/.test(trimmed)
  );
}

/** The accounts' IDs with one moved to a new place, for the order Rust is asked to store. */
export function movedAccountOrder(
  order: readonly number[],
  accountId: number,
  toIndex: number,
): number[] {
  const from = order.indexOf(accountId);
  if (from === -1) {
    return [...order];
  }
  const next = order.filter((id) => id !== accountId);
  next.splice(Math.max(0, Math.min(toIndex, next.length)), 0, accountId);
  return next;
}

/** Writes the edit into the cached status snapshot, so the interface shows it at once. */
function previewAppearance(
  queryClient: QueryClient,
  accountId: number,
  appearance: AccountAppearance,
): void {
  queryClient.setQueryData<{ accounts: AccountStatus[] }>(mailKeys.accountStatus, (current) =>
    current
      ? {
          ...current,
          accounts: current.accounts.map((status) =>
            status.id === accountId ? { ...status, appearance } : status,
          ),
        }
      : current,
  );
}

/**
 * Changes an account's name, color and icon. The change shows at once; Rust's pushed snapshot
 * confirms it, and a refusal (a taken name) puts the stored values back.
 */
export function useSetAccountAppearance() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ accountId, appearance }: { accountId: number; appearance: AccountAppearance }) =>
      readCommand(commands.setAccountAppearance(accountId, appearance), describeAccountError),
    onMutate: ({ accountId, appearance }) => previewAppearance(queryClient, accountId, appearance),
    onSettled: () => queryClient.invalidateQueries({ queryKey: mailKeys.accountStatus }),
  });
}

/** Stores the order of the accounts, first first. A refusal puts the stored order back. */
export function useReorderAccounts() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (order: number[]) =>
      readCommand(commands.reorderAccounts(order), describeAccountError),
    onMutate: (order) =>
      queryClient.setQueryData<{ accounts: AccountStatus[] }>(mailKeys.accountStatus, (current) =>
        current
          ? {
              ...current,
              accounts: order.flatMap((id) => current.accounts.filter((item) => item.id === id)),
            }
          : current,
      ),
    onSettled: () => queryClient.invalidateQueries({ queryKey: mailKeys.accountStatus }),
  });
}

/** What the account's stored mail adds up to. Read from the local database, never the provider. */
export function accountStatsQuery(accountId: number) {
  return queryOptions({
    queryKey: [...mailKeys.account(accountId), "stats"],
    queryFn: () => readCommand(commands.accountStats(accountId), describeCommandError),
    staleTime: 30_000,
  });
}
