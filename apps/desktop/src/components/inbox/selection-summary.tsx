import { Button } from "@hotkey/ui";
import type { CSSProperties } from "react";
import type { CommandId } from "../../lib/shortcuts/core";
import { useShortcuts } from "../shortcuts/provider";
import { ShortcutKeys } from "../shortcuts/shortcut-keys";

type SelectionSummaryProps = {
  count: number;
  /** Why changes are disabled, if they are. */
  organizeUnavailable: string | undefined;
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
    { name: "Archive", keys: shortcuts.label("archive"), run: archive },
    { name: "Move to trash", keys: shortcuts.label("trash"), run: trash },
    {
      name: allInSpam ? "Not spam" : "Report spam",
      keys: shortcuts.label("spam"),
      run: reportSpam,
    },
    {
      name: allRead ? "Mark as unread" : "Mark as read",
      keys: shortcuts.label("toggleRead") || shortcuts.label(readFallback),
      run: toggleRead,
    },
  ];
  const selectionKeys = [
    {
      name: "Extend",
      keys: [shortcuts.label("extendNext"), shortcuts.label("extendPrevious")],
    },
    { name: "Select all", keys: [shortcuts.label("selectAll")] },
    { name: "Stop selecting", keys: ["Esc"] },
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
            <li key={action.name}>
              <Button
                className="selection-action h-10 w-full justify-between rounded-none px-5 font-normal"
                variant="ghost"
                disabled={disabled}
                onClick={action.run}
              >
                {action.name}
                <ShortcutKeys label={action.keys} />
              </Button>
            </li>
          ))}
        </ul>
        <h3 className="selection-heading" style={stepOf(2)}>
          Selecting
        </h3>
        <dl className="selection-keys" style={stepOf(3)}>
          {selectionKeys.map((row) => (
            <div className="selection-key-row" key={row.name}>
              <dt className="selection-key-name">{row.name}</dt>
              <dd className="selection-key-caps">
                {row.keys.map((label) => (
                  <ShortcutKeys key={label} label={label} />
                ))}
              </dd>
            </div>
          ))}
        </dl>
      </div>
    </section>
  );
}
