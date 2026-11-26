import { Dialog } from "@hotkey/ui";
import { useQueryClient } from "@tanstack/react-query";
import { accountIconSaveKey } from "../../lib/account-profile";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { AccountIconMenu } from "../accounts/icon-menu";
import { ComposerDialog } from "../composer/dialog";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { CommandMenu } from "./command-menu";
import { ConnectAccount } from "./connect-account";
import { RemindMenu } from "./remind-menu";
import { ShortcutHelp } from "./shortcut-help";

const titles = {
  commands: "Command palette",
  shortcuts: "Keyboard shortcuts",
};
export function Dialogs() {
  const { overlay, accountIconTarget, palettePage, closePalettePage, setOverlay } =
    useUiPreferences();
  const queryClient = useQueryClient();
  const { accounts } = useAccounts();
  if (overlay === "compose") {
    return <ComposerDialog />;
  }
  if (overlay === "connect") {
    return <ConnectAccount />;
  }
  if (!overlay) {
    return null;
  }
  return (
    <Dialog
      key={overlay}
      open
      title={titles[overlay]}
      hideHeader={overlay === "commands"}
      className={overlay === "commands" ? "command-dialog" : undefined}
      onClose={() => {
        if (
          accountIconTarget === null ||
          !queryClient.isMutating({ mutationKey: accountIconSaveKey })
        ) {
          setOverlay(null);
        }
      }}
    >
      {overlay === "commands" &&
        (accountIconTarget !== null ? (
          <AccountIconMenu
            account={accounts.find(({ id }) => id === accountIconTarget)}
            onClose={() => setOverlay(null)}
          />
        ) : palettePage ? (
          <RemindMenu
            onRemind={palettePage.onRemind}
            onClear={palettePage.onClear}
            onClose={() => closePalettePage(palettePage)}
          />
        ) : (
          <CommandMenu />
        ))}
      {overlay === "shortcuts" && <ShortcutHelp />}
    </Dialog>
  );
}
