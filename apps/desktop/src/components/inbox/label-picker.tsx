import { Button, Dialog } from "@hotkey/ui";
import { type FormEvent, useState } from "react";
import { MAX_LABEL_NAME_LENGTH } from "../../lib/labels";
import type { Mailbox_Serialize } from "../../lib/tauri/generated/bindings";

type LabelPickerProps = {
  /** The account's own labels, as Rust lists them. */
  labels: Mailbox_Serialize[];
  /** The labels the selected message has now, as Rust last reported. */
  appliedLabelIds: ReadonlySet<number>;
  /** Rust is still recording the last change; further toggles wait for it. */
  busy: boolean;
  onToggle: (label: Mailbox_Serialize, apply: boolean) => void;
  /** Creates a label and applies it to the message. Resolves to an error message, or null. */
  onCreate: (name: string) => Promise<string | null>;
  onClose: () => void;
};

/**
 * Applies or removes the account's labels on the selected message, or creates a new one.
 * Every box reflects what Rust reports, so a change that fails or is refused leaves the
 * box as it was.
 */
export function LabelPicker({
  labels,
  appliedLabelIds,
  busy,
  onToggle,
  onCreate,
  onClose,
}: LabelPickerProps) {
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
      {labels.length === 0 && <p className="label-empty">This account has no labels yet.</p>}
      {/* Staying enabled while busy keeps keyboard focus on the box that was just used. */}
      <fieldset className="label-list" aria-busy={busy}>
        <legend className="sr-only">Labels on this message</legend>
        {labels.map((label) => {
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
      <form className="label-create" onSubmit={(event) => void createLabel(event)}>
        <label htmlFor="new-label-name" className="sr-only">
          New label name
        </label>
        <input
          id="new-label-name"
          value={newName}
          maxLength={MAX_LABEL_NAME_LENGTH}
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
