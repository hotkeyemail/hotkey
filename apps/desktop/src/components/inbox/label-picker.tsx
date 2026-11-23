import { Button, Dialog } from "@hotkey/ui";
import { type FormEvent, useState } from "react";
import { MAX_FOLDER_NAME_LENGTH } from "../../lib/folder-actions";
import { searchBy } from "../../lib/folders";
import type { Mailbox_Serialize } from "../../lib/tauri/generated/bindings";

type LabelPickerProps = {
  /** The account's own labels, as Rust lists them. */
  labels: Mailbox_Serialize[];
  /** The labels the selected message has now, as Rust last reported. */
  appliedLabelIds: ReadonlySet<number>;
  /** Rust is still recording the last change; further toggles wait for it. */
  busy: boolean;
  onToggle: (label: Mailbox_Serialize, apply: boolean) => void;
  /** Moves the conversation into the label: it gets the label and leaves the Inbox. */
  onMove: (label: Mailbox_Serialize) => void;
  /** Creates a label and applies it to the message. Resolves to an error message, or null. */
  onCreate: (name: string) => Promise<string | null>;
  onClose: () => void;
};

type PickerMode = "add" | "move";

/**
 * Applies or removes the account's labels on the selected message, moves it into one, or creates
 * a new one. "Add label" keeps the message in the Inbox; "Move to" also archives it. Labels are
 * listed by full path (`Clients/Acme`) and found by typing any part of it. Every box reflects what
 * Rust reports, so a change that fails or is refused leaves the box as it was.
 */
export function LabelPicker({
  labels,
  appliedLabelIds,
  busy,
  onToggle,
  onMove,
  onCreate,
  onClose,
}: LabelPickerProps) {
  const [mode, setMode] = useState<PickerMode>("add");
  const [filter, setFilter] = useState("");
  const shown = searchBy(labels, filter, (label) => label.name);
  const [newName, setNewName] = useState("");
  const [creating, setCreating] = useState(false);
  const [createError, setCreateError] = useState<string | null>(null);

  async function createLabel(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (creating || newName.trim() === "") {
      return;
    }
    setCreating(true);
    setCreateError(null);
    const failure = await onCreate(newName);
    setCreating(false);
    setCreateError(failure);
    if (failure === null) {
      setNewName("");
    }
  }

  return (
    <Dialog open title="Labels" onClose={onClose} className="label-dialog">
      <fieldset className="label-mode">
        <legend className="sr-only">What to do with the label</legend>
        <Button
          variant={mode === "add" ? "outline" : "ghost"}
          size="sm"
          aria-pressed={mode === "add"}
          onClick={() => setMode("add")}
        >
          Add label
        </Button>
        <Button
          variant={mode === "move" ? "outline" : "ghost"}
          size="sm"
          aria-pressed={mode === "move"}
          onClick={() => setMode("move")}
        >
          Move to
        </Button>
      </fieldset>
      {labels.length > 0 && (
        <input
          className="label-filter"
          value={filter}
          placeholder={mode === "add" ? "Find a label" : "Find a folder to move to"}
          aria-label="Find a label"
          autoComplete="off"
          onChange={(event) => setFilter(event.target.value)}
        />
      )}
      {labels.length === 0 && <p className="label-empty">This account has no labels yet.</p>}
      {labels.length > 0 && shown.length === 0 && <p className="label-empty">No label matches.</p>}
      {/* Staying enabled while busy keeps keyboard focus on the box that was just used. */}
      {mode === "add" ? (
        <fieldset className="label-list" aria-busy={busy}>
          <legend className="sr-only">Labels on this message</legend>
          {shown.map((label) => {
            const applied = appliedLabelIds.has(label.id);
            return (
              <label key={label.id}>
                <input
                  type="checkbox"
                  checked={applied}
                  onChange={() => {
                    if (!busy) {
                      onToggle(label, !applied);
                    }
                  }}
                />
                <span>{label.name}</span>
              </label>
            );
          })}
        </fieldset>
      ) : (
        <ul className="label-list" aria-busy={busy} aria-label="Folders to move to">
          {shown.map((label) => (
            <li key={label.id}>
              <button
                type="button"
                className="label-move"
                disabled={busy}
                onClick={() => {
                  onMove(label);
                  onClose();
                }}
              >
                {label.name}
              </button>
            </li>
          ))}
        </ul>
      )}
      <form className="label-create" onSubmit={(event) => void createLabel(event)}>
        <label htmlFor="new-label-name" className="sr-only">
          New label name
        </label>
        <input
          id="new-label-name"
          value={newName}
          maxLength={MAX_FOLDER_NAME_LENGTH}
          placeholder="New label"
          autoComplete="off"
          aria-describedby={createError ? "new-label-error" : undefined}
          onChange={(event) => setNewName(event.target.value)}
        />
        <Button
          type="submit"
          variant="outline"
          size="sm"
          disabled={creating || busy || newName.trim() === ""}
        >
          {creating ? "Creating…" : "Create and apply"}
        </Button>
        {createError && (
          <p id="new-label-error" role="alert">
            {createError}
          </p>
        )}
      </form>
    </Dialog>
  );
}
