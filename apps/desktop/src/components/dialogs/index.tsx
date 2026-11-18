import { Dialog } from "@hotkey/ui";
import { useUiPreferences } from "../ui-preferences";
import { CommandMenu } from "./command-menu";
import { ComposePreview } from "./compose-preview";
import { ConnectPreview } from "./connect-preview";
import { ShortcutHelp } from "./shortcut-help";

const titles = {
  commands: "Command palette",
  shortcuts: "Keyboard shortcuts",
  connect: "Connect an account",
};
export function Dialogs() {
  const { overlay, setOverlay } = useUiPreferences();
  if (overlay === "compose") {
    return <ComposePreview />;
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
      {overlay === "connect" && <ConnectPreview />}
    </Dialog>
  );
}
