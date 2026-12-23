import { Toaster } from "@hotkey/ui";
import { useLocation } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { type AppToastData, canKeyDismiss } from "../../lib/toasts";
import { SendToast } from "../composer/send-status";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";
import { toastIcon } from "./toast-icon";

export function AppToaster({ children }: { children: ReactNode }) {
  const shortcuts = useShortcuts();
  const inInbox = useLocation({ select: (location) => location.pathname === "/" });
  return (
    <Toaster<AppToastData>
      isHidden={({ data }) => data?.isUndoOfferOpen !== undefined && !inInbox}
      renderIcon={({ data }) => toastIcon(data?.icon)}
      renderContent={({ id, data }) => data?.send && <SendToast toastId={id} {...data.send} />}
      getActionKey={({ data }) => (data?.isUndoOfferOpen ? shortcuts.label("undo") : undefined)}
      dismissKey={shortcuts.label("dismissToast")}
      canKeyDismiss={({ data }) => canKeyDismiss(data, inInbox)}
      getActionProps={({ data }) =>
        data?.isUndoOfferOpen
          ? {
              title: shortcuts.label("undo"),
              disabled: !data.isUndoOfferOpen(),
              onClick: () => {
                if (data.isUndoOfferOpen?.()) {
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
