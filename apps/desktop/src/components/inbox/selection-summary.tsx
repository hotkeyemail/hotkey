import { Button } from "@hotkey/ui";
import { ArchiveIcon, CheckIcon, CircleIcon, SpamIcon, TrashIcon } from "@hotkey/ui/icons";
import type { CSSProperties } from "react";
import type { CommandId } from "../../lib/shortcuts/core";
import { useShortcuts } from "../shortcuts/provider";
import { ShortcutKeys } from "../shortcuts/shortcut-keys";

type SelectionSummaryProps = {
  count: number;
  /** Why changes are disabled, if they are. */
  organizeUnavailable: string | undefined;
  /** Why reporting spam is disabled, if it is. */
  spamUnavailable: string | undefined;
  organizing: boolean;
  allRead: boolean;
  allInSpam: boolean;
  archive: () => void;
  trash: () => void;
  reportSpam: () => void;
  toggleRead: () => void;
  clear: () => void;
};

const stepOf = (step: number) => ({ "--step": step }) as CSSProperties;

/** Stands in for the reader while several conversations are selected. */
export function SelectionSummary({
  count,
  organizeUnavailable,
  spamUnavailable,
  organizing,
  allRead,
  allInSpam,
  archive,
  trash,
  reportSpam,
  toggleRead,
  clear,
}: SelectionSummaryProps) {
  const shortcuts = useShortcuts();
  const disabled = organizing || organizeUnavailable !== undefined;
  const readFallback: CommandId = allRead ? "markUnread" : "markRead";
  const actions = [
    { name: "Archive", icon: ArchiveIcon, keys: shortcuts.label("archive"), run: archive },
    { name: "Move to trash", icon: TrashIcon, keys: shortcuts.label("trash"), run: trash },
    {
      name: allInSpam ? "Not spam" : "Report spam",
      icon: SpamIcon,
      keys: shortcuts.label("spam"),
      run: reportSpam,
      unavailable: spamUnavailable,
    },
    {
      name: allRead ? "Mark as unread" : "Mark as read",
      icon: allRead ? CircleIcon : CheckIcon,
      keys: shortcuts.label("toggleRead") || shortcuts.label(readFallback),
      run: toggleRead,
    },
  ];
  return (
    <section className="reader selection-summary" aria-label="Selected conversations">
      <header className="reader-toolbar" data-tauri-drag-region>
        <h2 className="selection-title" role="status">
          {count} selected
        </h2>
        <Button className="selection-clear" variant="ghost" size="sm" onClick={clear}>
          Clear
          <ShortcutKeys label="Esc" />
        </Button>
      </header>
      <div className="selection-body">
        <div className="selection-panel">
          {organizeUnavailable && (
            <p className="selection-note" style={stepOf(0)}>
              {organizeUnavailable}
            </p>
          )}
          <h3 className="selection-heading" style={stepOf(0)}>
            Apply to all
          </h3>
          <ul className="selection-actions" style={stepOf(1)}>
            {actions.map((action) => (
              <li className="selection-item" key={action.name}>
                <Button
                  className="selection-action h-10 w-full justify-start gap-3 rounded-none px-5 font-normal"
                  variant="ghost"
                  disabled={disabled || action.unavailable !== undefined}
                  title={action.unavailable}
                  onClick={action.run}
                >
                  <action.icon aria-hidden="true" />
                  <span className="selection-action-name">{action.name}</span>
                  <ShortcutKeys label={action.keys} />
                </Button>
              </li>
            ))}
          </ul>
        </div>
      </div>
    </section>
  );
}
