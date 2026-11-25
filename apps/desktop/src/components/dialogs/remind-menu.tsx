import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandShortcut,
} from "@hotkey/ui";
import { ClockIcon, TrashIcon } from "@hotkey/ui/icons";
import { useState } from "react";
import { searchBy } from "../../lib/fuzzy";
import {
  describeReminderTime,
  formatReminderTime,
  parseReminderText,
  reminderPresets,
} from "../../lib/reminders";

type RemindMenuProps = {
  onRemind: (at: Date) => Promise<boolean>;
  onClear: (() => Promise<boolean>) | undefined;
  onClose: () => void;
};

export function RemindMenu({ onRemind, onClear, onClose }: RemindMenuProps) {
  const [opened] = useState(() => new Date());
  const [text, setText] = useState("");
  const [reminding, setReminding] = useState(false);
  const [failed, setFailed] = useState(false);
  const now = new Date();
  const typed = parseReminderText(text, now);
  const presets = searchBy(reminderPresets(opened), text, (preset) => preset.label);
  const clearLabel = "Remove reminder & move to Inbox";
  const clearShown =
    onClear !== undefined && searchBy([clearLabel], text, (label) => label).length > 0;
  const misunderstood = text.trim() !== "" && typed === null && presets.length === 0 && !clearShown;

  function remindAt(at: Date): Promise<boolean> {
    return at > new Date() ? onRemind(at) : Promise.resolve(false);
  }

  function remindTyped(): Promise<boolean> {
    const at = parseReminderText(text, new Date());
    return at ? onRemind(at) : Promise.resolve(false);
  }

  async function remind(change: () => Promise<boolean>) {
    if (reminding) {
      return;
    }
    setReminding(true);
    setFailed(false);
    const done = await change();
    setReminding(false);
    if (done) {
      onClose();
    } else {
      setFailed(true);
    }
  }

  return (
    <Command label="Remind me" loop shouldFilter={false}>
      <div className="palette-search">
        <ClockIcon size={20} className="size-5" />
        <CommandInput
          autoFocus
          className="h-16 text-base"
          aria-label="Remind me"
          placeholder="Remind me… tomorrow 3pm, friday, in 2 days"
          readOnly={reminding}
          value={text}
          onValueChange={setText}
        />
        <kbd>esc</kbd>
      </div>
      {failed && (
        <p className="palette-notice" role="alert">
          The reminder could not be set. Try again.
        </p>
      )}
      <CommandList>
        {misunderstood && <CommandEmpty>That time is not understood.</CommandEmpty>}
        <CommandGroup>
          {typed && (
            <CommandItem
              key="typed"
              value="typed"
              disabled={reminding}
              onSelect={() => void remind(() => remindTyped())}
            >
              <span className="command-description">{describeReminderTime(typed, now)}</span>
              <CommandShortcut>{formatReminderTime(typed, now)}</CommandShortcut>
            </CommandItem>
          )}
          {presets.map((preset) => (
            <CommandItem
              key={preset.id}
              value={preset.id}
              disabled={reminding}
              onSelect={() => void remind(() => remindAt(preset.at))}
            >
              <span className="command-description">{preset.label}</span>
              <CommandShortcut>{formatReminderTime(preset.at, opened)}</CommandShortcut>
            </CommandItem>
          ))}
          {clearShown && onClear && (
            <CommandItem
              key="clear"
              value="clear"
              disabled={reminding}
              onSelect={() => void remind(onClear)}
            >
              <TrashIcon className="remind-remove-icon" />
              <span className="command-description">{clearLabel}</span>
            </CommandItem>
          )}
        </CommandGroup>
      </CommandList>
      <footer className="dialog-foot">
        ↑ ↓ to navigate <span>↵ to remind · Esc to close</span>
      </footer>
    </Command>
  );
}
