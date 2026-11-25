import { Dialog, Input } from "@hotkey/ui";
import { type FormEvent, useState } from "react";
import { parseReminderText, reminderPresets } from "../../lib/reminders";

type RemindPickerProps = {
  busy: boolean;
  onRemind: (at: Date) => Promise<boolean>;
  onClose: () => void;
};

const whenFormat = new Intl.DateTimeFormat(undefined, {
  weekday: "short",
  month: "short",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

/**
 * Sets a reminder for the selected conversation: a preset, or a time typed in plain words. The
 * conversation leaves the Inbox until then.
 */
export function RemindPicker({ busy, onRemind, onClose }: RemindPickerProps) {
  const [opened] = useState(() => new Date());
  const [text, setText] = useState("");
  const [reminding, setReminding] = useState(false);
  const [failed, setFailed] = useState(false);
  const pending = busy || reminding;
  const typed = parseReminderText(text, opened);
  const presets = reminderPresets(opened);

  async function remind(at: Date) {
    if (pending) {
      return;
    }
    setReminding(true);
    setFailed(false);
    const done = await onRemind(at);
    setReminding(false);
    if (done) {
      onClose();
    } else {
      setFailed(true);
    }
  }

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const at = typed ?? (text.trim() === "" ? presets[0]?.at : undefined);
    if (at) {
      void remind(at);
    }
  }

  return (
    <Dialog
      open
      title="Remind me"
      onClose={() => {
        if (!pending) {
          onClose();
        }
      }}
      className="label-dialog"
    >
      <form onSubmit={submit}>
        <label htmlFor="remind-time" className="sr-only">
          When to remind you
        </label>
        <Input
          id="remind-time"
          className="label-filter"
          value={text}
          disabled={pending}
          placeholder="Tomorrow 3pm, friday, in 2 days"
          autoComplete="off"
          aria-describedby={text.trim() !== "" && typed === null ? "remind-problem" : undefined}
          onChange={(event) => setText(event.target.value)}
        />
      </form>
      {text.trim() !== "" && typed === null && (
        <p id="remind-problem" className="label-empty">
          That time is not understood.
        </p>
      )}
      <ul className="label-list" aria-busy={pending} aria-label="When to remind you">
        {typed && (
          <li>
            <button
              type="button"
              className="label-move"
              disabled={pending}
              onClick={() => void remind(typed)}
            >
              {whenFormat.format(typed)}
            </button>
          </li>
        )}
        {presets.map((preset) => (
          <li key={preset.id}>
            <button
              type="button"
              className="label-move"
              disabled={pending}
              onClick={() => void remind(preset.at)}
            >
              {preset.label} · {whenFormat.format(preset.at)}
            </button>
          </li>
        ))}
      </ul>
      {failed && <p role="alert">The reminder could not be set. Try again.</p>}
    </Dialog>
  );
}
