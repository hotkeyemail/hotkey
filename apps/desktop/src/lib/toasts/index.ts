import { createToastManager } from "@hotkey/ui";
import type { LastChange } from "../organize-undo";
import type { OutgoingMessage } from "../tauri/generated/bindings";

export type ToastIconName =
  | "archive"
  | "trash"
  | "spam"
  | "inbox"
  | "read"
  | "unread"
  | "star"
  | "folder"
  | "info"
  | "keyboard"
  | "reload";

export type AppToastData = {
  icon?: ToastIconName;
  /** Set on the Undo reminder, which only the inbox can act on. */
  canUndo?: (change: LastChange | null) => boolean;
  /** Set on the toast that follows a queued message. */
  send?: { accountId: number; queued: OutgoingMessage };
};

/** The one stack of transient feedback, kept outside React so any event handler can post. */
export const appToasts = createToastManager<AppToastData>();
