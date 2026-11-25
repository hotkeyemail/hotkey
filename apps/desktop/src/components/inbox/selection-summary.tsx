import { Button } from "@hotkey/ui";
import type { CommandId } from "../../lib/shortcuts/core";
import { useShortcuts } from "../shortcuts/provider";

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
  const titled = (action: string, id: CommandId) => {
    const keys = shortcuts.label(id);
    return keys ? `${action} · ${keys}` : action;
  };
  return (
    <section className="reader selection-summary" aria-label="Selected conversations">
      <h2>{count} selected</h2>
      <p>{organizeUnavailable ?? "Choose an action for all of them."}</p>
      <div className="selection-actions">
        <Button
          variant="outline"
          size="sm"
          disabled={disabled}
          title={titled("Archive", "archive")}
          onClick={archive}
        >
          Archive
        </Button>
        <Button
          variant="outline"
          size="sm"
          disabled={disabled}
          title={titled("Move to trash", "trash")}
          onClick={trash}
        >
          Trash
        </Button>
        <Button
          variant="outline"
          size="sm"
          disabled={disabled}
          title={titled("Report spam", "spam")}
          onClick={reportSpam}
        >
          {allInSpam ? "Not spam" : "Report spam"}
        </Button>
        <Button
          variant="outline"
          size="sm"
          disabled={disabled}
          title={titled("Mark read or unread", "toggleRead")}
          onClick={toggleRead}
        >
          {allRead ? "Mark as unread" : "Mark as read"}
        </Button>
        <Button variant="ghost" size="sm" onClick={clear}>
          Clear selection
        </Button>
      </div>
    </section>
  );
}
