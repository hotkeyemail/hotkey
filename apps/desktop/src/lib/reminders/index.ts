import { type QueryClient, queryOptions } from "@tanstack/react-query";
import { describeCommandError } from "../error";
import { mailKeys } from "../mail";
import {
  commands,
  type ReminderList,
  type ReminderUndo,
  type RestoreReminderRequest,
} from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

export { inboxRows } from "./rows";
export {
  describeReminderTime,
  detectedDateReminder,
  formatReminderTime,
  parseReminderText,
  type ReminderPreset,
  type ReminderUrgency,
  reminderPresets,
  reminderUrgency,
} from "./time";
export type { ReminderList, ReminderUndo };

export const remindersKey = [...mailKeys.unified, "reminders"];

/** The soonest reminders, or with `unreadOnly` the soonest of those with unread mail. */
export function remindersQuery(unreadOnly: boolean) {
  return queryOptions({
    queryKey: [...remindersKey, { unreadOnly }],
    queryFn: () => readCommand(commands.reminders({ unreadOnly }), describeCommandError),
  });
}

function refreshMail(queryClient: QueryClient, accountId: number): Promise<unknown> {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: mailKeys.account(accountId) }),
    queryClient.invalidateQueries({ queryKey: mailKeys.unified }),
  ]);
}

export async function setReminder(
  queryClient: QueryClient,
  accountId: number,
  threadId: number,
  dueAt: Date,
): Promise<ReminderUndo> {
  try {
    return await readCommand(
      commands.setReminder({ accountId, threadId, dueAt: String(dueAt.getTime()) }),
      describeCommandError,
    );
  } finally {
    await refreshMail(queryClient, accountId);
  }
}

export async function restoreReminder(
  queryClient: QueryClient,
  request: RestoreReminderRequest,
): Promise<void> {
  try {
    await readCommand(commands.restoreReminder(request), describeCommandError);
  } finally {
    await refreshMail(queryClient, request.accountId);
  }
}

export async function clearReminder(
  queryClient: QueryClient,
  accountId: number,
  threadId: number,
): Promise<ReminderUndo> {
  try {
    return await readCommand(commands.clearReminder({ accountId, threadId }), describeCommandError);
  } finally {
    await refreshMail(queryClient, accountId);
  }
}
