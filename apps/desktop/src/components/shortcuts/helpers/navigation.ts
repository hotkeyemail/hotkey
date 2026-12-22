import { type ActionId, accountCommandIds, type CommandId } from "../../../lib/shortcuts";

/** The commands this module runs. Each one only changes what the window shows. */
const navigationCommands = [
  "inbox",
  "goStarred",
  "goSent",
  "goDrafts",
  "goTrash",
  "goSpam",
  "goReminders",
  "switchAccount",
  "showAllAccounts",
  ...accountCommandIds,
] as const satisfies readonly CommandId[];

export type NavigationCommand = (typeof navigationCommands)[number];
type AccountCommand = (typeof accountCommandIds)[number];
export type MailboxCommand = Exclude<
  NavigationCommand,
  AccountCommand | "inbox" | "goDrafts" | "goReminders" | "switchAccount" | "showAllAccounts"
>;

export function isNavigationCommand(id: ActionId): id is NavigationCommand {
  return navigationCommands.some((command) => command === id);
}

export function isAccountCommand(id: ActionId): id is AccountCommand {
  return accountCommandIds.some((command) => command === id);
}
