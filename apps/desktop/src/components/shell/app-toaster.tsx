import { Toaster } from "@hotkey/ui";
import { useLocation } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { type AppToastData, canKeyDismiss } from "../../lib/toasts";
import { SendToast } from "../composer/send-status";
import { useLastChange } from "../inbox/hooks/use-last-change";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";
import { toastIcon } from "./toast-icon";

export function AppToaster({ children }: { children: ReactNode }) {
  const shortcuts = useShortcuts();
  const { lastChange } = useLastChange();
  const inInbox = useLocation({ select: (location) => location.pathname === "/" });
  return (
    <Toaster<AppToastData>
      isHidden={({ data }) => data?.canUndo !== undefined && !inInbox}
      renderIcon={({ data }) => toastIcon(data?.icon)}
      renderContent={({ id, data }) => data?.send && <SendToast toastId={id} {...data.send} />}
      getActionKey={({ data }) => (data?.canUndo ? shortcuts.label("undo") : undefined)}
      dismissKey={shortcuts.label("dismissToast")}
      canKeyDismiss={({ data }) => canKeyDismiss(data, inInbox)}
      getActionProps={({ data }) =>
        data?.canUndo
          ? {
              title: shortcuts.label("undo"),
              disabled: !data?.canUndo?.(lastChange),
              onClick: () => {
                if (data?.canUndo?.(lastChange)) {
                  shortcuts.execute("undo");
                }
              },
            }
          : {}
      }
    >
      {children}
    </Toaster>
  );
}
