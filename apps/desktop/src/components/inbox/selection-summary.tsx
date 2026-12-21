import { Button } from "@hotkey/ui";
import { ArchiveIcon, CheckIcon, CircleIcon, SpamIcon, TrashIcon } from "@hotkey/ui/icons";
import type { CSSProperties } from "react";
import type { CommandId } from "../../lib/shortcuts";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";
import { ShortcutKeys } from "../shortcuts/shortcut-keys";
import type { ActionDescriptions, DescribedAction } from "./helpers/conversation-actions";

type SelectionSummaryProps = {
  count: number;
  /** What each button shows and runs. */
  actions: Pick<ActionDescriptions, "archive" | "trash" | "spam" | "toggleRead">;
  /** The reasons worth spelling out, when the buttons cannot be used. */
  reasons: { organize: string | undefined; spam: string | undefined };
  perform: (described: DescribedAction) => void;
  clear: () => void;
};

const stepOf = (step: number) => ({ "--step": step }) as CSSProperties;

export function SelectionSummary({
  count,
  actions,
  reasons,
  perform,
  clear,
}: SelectionSummaryProps) {
  const shortcuts = useShortcuts();
  const { archive, trash, spam, toggleRead } = actions;
  const marksUnread = toggleRead.change.kind === "setUnread" && toggleRead.change.unread;
  const readFallback: CommandId = marksUnread ? "markUnread" : "markRead";
  const buttons = [
    { action: archive, icon: ArchiveIcon, keys: shortcuts.label("archive") },
    { action: trash, icon: TrashIcon, keys: shortcuts.label("trash") },
    { action: spam, icon: SpamIcon, keys: shortcuts.label("spam"), reason: reasons.spam },
    {
      action: toggleRead,
      icon: marksUnread ? CircleIcon : CheckIcon,
      keys: shortcuts.label("toggleRead") || shortcuts.label(readFallback),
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
          {reasons.organize && (
            <p className="selection-note" style={stepOf(0)}>
              {reasons.organize}
            </p>
          )}
          <h3 className="selection-heading" style={stepOf(0)}>
            Apply to all
          </h3>
          <ul className="selection-actions" style={stepOf(1)}>
            {buttons.map(({ action, icon: Icon, keys, reason }) => (
              <li className="selection-item" key={action.title}>
                <Button
                  className="selection-action h-10 w-full justify-start gap-3 rounded-none px-5 font-normal"
                  variant="ghost"
                  disabled={action.unavailable !== undefined}
                  title={reason}
                  onClick={() => perform(action)}
                >
                  <Icon aria-hidden="true" />
                  <span className="selection-action-name">{action.title}</span>
                  <ShortcutKeys label={keys} />
                </Button>
              </li>
            ))}
          </ul>
        </div>
      </div>
    </section>
  );
}
