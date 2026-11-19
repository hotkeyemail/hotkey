import { Dialog } from "@hotkey/ui";
import { ComposerDialog } from "../composer/dialog";
import { useUiPreferences } from "../ui-preferences";
import { CommandMenu } from "./command-menu";
import { ConnectAccount } from "./connect-account";
import { ShortcutHelp } from "./shortcut-help";

const titles = {
  commands: "Command palette",
  shortcuts: "Keyboard shortcuts",
};
export function Dialogs() {
  const { overlay, setOverlay } = useUiPreferences();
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
      onClose={() => setOverlay(null)}
    >
      {overlay === "commands" && <CommandMenu />}
      {overlay === "shortcuts" && <ShortcutHelp />}
    </Dialog>
  );
}
