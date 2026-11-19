import { Dialog } from "@hotkey/ui";
import type { Mailbox_Serialize } from "../../lib/tauri/generated/bindings";

type LabelPickerProps = {
  /** The account's own labels, as Rust lists them. */
  labels: Mailbox_Serialize[];
  /** The labels the selected message has now, as Rust last reported. */
  appliedLabelIds: ReadonlySet<number>;
  /** Rust is still recording the last change; further toggles wait for it. */
  busy: boolean;
  onToggle: (label: Mailbox_Serialize, apply: boolean) => void;
  onClose: () => void;
};

/**
 * Applies or removes the account's labels on the selected message. Every box reflects
 * what Rust reports, so a change that fails or is refused leaves the box as it was.
 */
export function LabelPicker({
  labels,
  appliedLabelIds,
  busy,
  onToggle,
  onClose,
}: LabelPickerProps) {
  return (
    <Dialog open title="Labels" onClose={onClose} className="label-dialog">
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
    </Dialog>
  );
}
