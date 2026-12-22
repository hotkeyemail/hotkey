import { Dialog } from "@hotkey/ui";
import { useSyncExternalStore } from "react";
import { dialogOf, type PaletteEntry } from "../../lib/overlays";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { AccountIconMenu } from "../accounts/icon-menu";
import { CommandMenu } from "./command-menu";
import { ConnectAccount } from "./connect-account";
import { FolderPalette } from "./folder-palette";
import { useOverlays } from "./hooks/use-overlays";
import type { PalettePage } from "./palette-page";
import { RemindMenu } from "./remind-menu";
import { ShortcutHelp } from "./shortcut-help";

export function Dialogs() {
  const overlays = useOverlays();
  const overlay = useSyncExternalStore(overlays.subscribe, overlays.snapshot);
  const { accounts } = useAccounts();
  switch (overlay?.kind) {
    case undefined:
      return null;
    case "connectAccount":
      return <ConnectAccount />;
    case "shortcutHelp":
      return (
        <Dialog open title="Keyboard shortcuts" key={dialogOf(overlay)} onClose={overlays.back}>
          <ShortcutHelp />
        </Dialog>
      );
    case "palette":
    case "accountIcon":
      return (
        <Dialog
          key={dialogOf(overlay)}
          open
          title="Command palette"
          hideHeader
          focusFallback={paletteFocusFallback}
          className="command-dialog"
          onClose={overlays.back}
        >
          {overlay.kind === "accountIcon" ? (
            <AccountIconMenu
              account={accounts.find(({ id }) => id === overlay.accountId)}
              holdOpen={overlays.holdOpen}
              onClose={() => overlays.finish(overlay)}
            />
          ) : (
            overlay.pages.map((page, index) => {
              const active = index === overlay.pages.length - 1;
              return (
                <div
                  key={page === "commands" ? page : page.kind}
                  hidden={!active}
                  ref={active ? focusPalettePage : undefined}
                >
                  <PaletteEntryContent page={page} />
                </div>
              );
            })
          )}
        </Dialog>
      );
  }
}

function PaletteEntryContent({ page }: { page: PaletteEntry<PalettePage> }) {
  const overlays = useOverlays();
  if (page === "commands") {
    return <CommandMenu />;
  }
  switch (page.kind) {
    case "remind":
      return (
        <RemindMenu
          onRemind={page.onRemind}
          onClear={page.onClear}
          onClose={() => overlays.finish(page)}
        />
      );
    case "folderAccount":
    case "folderTarget":
    case "folderName":
    case "folderRename":
    case "folderDelete":
    case "folderMove":
    case "folderCreateAndMove":
      return <FolderPalette page={page} runTask={overlays.holdOpen} />;
  }
}

function focusPalettePage(element: HTMLDivElement | null) {
  element?.querySelector<HTMLInputElement>("input")?.focus();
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
