import { Button } from "@hotkey/ui";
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
  return (
    <section className="reader selection-summary" aria-label="Selected conversations">
      <h2 className="selection-title">{count} selected</h2>
      <p className="selection-note">{organizeUnavailable ?? "Choose an action for all of them."}</p>
      <ul className="selection-actions">
        {actions.map((action) => (
          <li key={action.name}>
            <Button
              className="selection-action"
              variant="outline"
              disabled={disabled}
              onClick={action.run}
            >
              {action.name}
              <ShortcutKeys label={action.keys} />
            </Button>
          </li>
        ))}
      </ul>
      <dl className="selection-keys">
        <div className="selection-key-row">
          <dt className="selection-key-name">Extend the selection</dt>
          <dd className="selection-key-caps">
            <ShortcutKeys label={shortcuts.label("extendNext")} />
            <ShortcutKeys label={shortcuts.label("extendPrevious")} />
          </dd>
        </div>
        <div className="selection-key-row">
          <dt className="selection-key-name">Select all</dt>
          <dd className="selection-key-caps">
            <ShortcutKeys label={shortcuts.label("selectAll")} />
          </dd>
        </div>
        <div className="selection-key-row">
          <dt className="selection-key-name">Stop selecting</dt>
          <dd className="selection-key-caps">
            <ShortcutKeys label="Esc" />
          </dd>
        </div>
      </dl>
      <Button variant="ghost" size="sm" onClick={clear}>
        Clear selection
      </Button>
    </section>
  );
}
