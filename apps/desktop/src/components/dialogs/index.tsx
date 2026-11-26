import { Dialog } from "@hotkey/ui";
import { useQueryClient } from "@tanstack/react-query";
import { useRef } from "react";
import { accountIconSaveKey } from "../../lib/account-profile";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { AccountIconMenu } from "../accounts/icon-menu";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { CommandMenu } from "./command-menu";
import { ConnectAccount } from "./connect-account";
import { FolderPalette } from "./folder-palette";
import { RemindMenu } from "./remind-menu";
import { ShortcutHelp } from "./shortcut-help";

const titles = {
  commands: "Command palette",
  shortcuts: "Keyboard shortcuts",
};
export function Dialogs() {
  const {
    overlay,
    accountIconTarget,
    palettePages,
    backPalettePage,
    closePalettePage,
    setOverlay,
  } = useUiPreferences();
  const folderTask = useRef(false);

  async function runFolderTask(task: () => Promise<void>) {
    if (folderTask.current) {
      return;
    }
    folderTask.current = true;
    try {
      await task();
    } finally {
      folderTask.current = false;
    }
  }
  const queryClient = useQueryClient();
  const { accounts } = useAccounts();
  if (overlay === "connect") {
    return <ConnectAccount />;
  }
  if (!overlay) {
    return null;
  }
  const pages = palettePages.length ? palettePages : [null];
  return (
    <Dialog
      key={overlay}
      open
      title={titles[overlay]}
      hideHeader={overlay === "commands"}
      focusFallback={overlay === "commands" ? paletteFocusFallback : undefined}
      className={overlay === "commands" ? "command-dialog" : undefined}
      onClose={() => {
        if (
          folderTask.current ||
          (accountIconTarget !== null &&
            queryClient.isMutating({ mutationKey: accountIconSaveKey }))
        ) {
          return;
        }
        backPalettePage();
      }}
    >
      {overlay === "commands" &&
        (accountIconTarget !== null ? (
          <AccountIconMenu
            account={accounts.find(({ id }) => id === accountIconTarget)}
            onClose={() => setOverlay(null)}
          />
        ) : (
          pages.map((page, index) => {
            const active = index === pages.length - 1;
            return (
              <div
                key={page?.kind ?? "commands"}
                hidden={!active}
                ref={active ? focusPalettePage : undefined}
              >
                {page === null ? (
                  <CommandMenu />
                ) : page.kind === "remind" ? (
                  <RemindMenu
                    onRemind={page.onRemind}
                    onClear={page.onClear}
                    onClose={() => closePalettePage(page)}
                  />
                ) : (
                  <FolderPalette page={page} runTask={runFolderTask} />
                )}
              </div>
            );
          })
        ))}
      {overlay === "shortcuts" && <ShortcutHelp />}
    </Dialog>
  );
}

function focusPalettePage(element: HTMLDivElement | null) {
  const target =
    element?.querySelector<HTMLElement>("[data-palette-focus]") ??
    element?.querySelector<HTMLElement>("input, button");
  target?.focus();
}

function paletteFocusFallback(trigger: HTMLElement) {
  const folderSection = trigger.closest(".sidebar-folders");
  if (folderSection) {
    const rows = Array.from(folderSection.querySelectorAll<HTMLElement>(".folder-link")).filter(
      (row) => !row.closest("[inert]"),
    );
    const index = rows.indexOf(trigger);
    const candidates = [
      ...rows.slice(index + 1),
      ...rows.slice(0, Math.max(index, 0)).reverse(),
      folderSection.querySelector<HTMLElement>(".folders-add:not(:disabled)"),
    ];
    return () => candidates.find((row) => row?.isConnected && !row.closest("[inert]"))?.focus();
  }
  const list = trigger.closest(".inbox-list");
  return () => list?.querySelector<HTMLElement>("[data-message][tabindex='0']")?.focus();
}
