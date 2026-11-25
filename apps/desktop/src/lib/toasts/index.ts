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
  | "reload"
  | "reminder"
  | "undo";

export type AppToastData = {
  icon?: ToastIconName;
  /** Set on hints that follow the keyboard, which the dismiss command skips. */
  keyHint?: boolean;
  /** Set on the Undo reminder, which only the inbox can act on. */
  canUndo?: (change: LastChange | null) => boolean;
  /** Set on the toast that follows a queued message. */
  send?: { accountId: number; queued: OutgoingMessage };
};

export const toastManager = createToastManager<AppToastData>();

type ToastOptions = Parameters<typeof toastManager.add>[0] & { id: string };

const openToasts = new Map<string, AppToastData>();

/** Whether the dismiss command may close a toast on this screen. */
export function canKeyDismiss(data: AppToastData | undefined, inInbox: boolean): boolean {
  return !data?.keyHint && (inInbox || data?.canUndo === undefined);
}

/** The one stack of transient feedback, kept outside React so any event handler can post. */
export const appToasts = {
  add(options: ToastOptions): string {
    openToasts.set(options.id, options.data ?? {});
    return toastManager.add({
      ...options,
      onClose: () => {
        openToasts.delete(options.id);
        options.onClose?.();
      },
    });
  },
  close(id: string): void {
    openToasts.delete(id);
    toastManager.close(id);
  },
  /** The newest open toast the dismiss command may close. */
  keyTarget(inInbox: boolean): string | undefined {
    return [...openToasts].reverse().find(([, data]) => canKeyDismiss(data, inInbox))?.[0];
  },
};
