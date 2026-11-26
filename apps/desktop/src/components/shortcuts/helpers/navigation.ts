import { type ActionId, accountCommandIds, type CommandId } from "../../../lib/shortcuts";

/** The commands this module runs. Each one only changes what the window shows. */
export const navigationCommands: CommandId[] = [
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
];

export function isNavigationCommand(id: ActionId): id is CommandId {
  return navigationCommands.some((command) => command === id);
}
