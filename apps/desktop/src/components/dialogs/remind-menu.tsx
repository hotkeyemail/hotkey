import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
} from "@hotkey/ui";
import { CalendarIcon, ClockIcon, type IconProps, MoonIcon, SunIcon } from "@hotkey/ui/icons";
import { type ComponentType, useState } from "react";
import { searchBy } from "../../lib/fuzzy";
import { parseReminderText, type ReminderPreset, reminderPresets } from "../../lib/reminders";

type RemindMenuProps = {
  onRemind: (at: Date) => Promise<boolean>;
  onClose: () => void;
};

const presetIcons: Record<ReminderPreset["id"], ComponentType<IconProps>> = {
  laterToday: MoonIcon,
  tomorrow: SunIcon,
  weekend: CalendarIcon,
  nextWeek: CalendarIcon,
  nextMonth: CalendarIcon,
};

const whenFormat = new Intl.DateTimeFormat(undefined, {
  weekday: "short",
  month: "short",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

export function RemindMenu({ onRemind, onClose }: RemindMenuProps) {
  const [opened] = useState(() => new Date());
  const [text, setText] = useState("");
  const [reminding, setReminding] = useState(false);
  const [failed, setFailed] = useState(false);
  const typed = parseReminderText(text, opened);
  const presets = searchBy(reminderPresets(opened), text, (preset) => preset.label);
  const misunderstood = text.trim() !== "" && typed === null && presets.length === 0;

  async function remind(at: Date) {
    if (reminding) {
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
              onSelect={() => void remind(typed)}
            >
              <ClockIcon />
              <span className="command-description">{whenFormat.format(typed)}</span>
            </CommandItem>
          )}
          {presets.map((preset) => {
            const Icon = presetIcons[preset.id];
            return (
              <CommandItem
                key={preset.id}
                value={preset.id}
                disabled={reminding}
                onSelect={() => void remind(preset.at)}
              >
                <Icon />
                <span className="command-description">{preset.label}</span>
                <small className="command-reason">{whenFormat.format(preset.at)}</small>
              </CommandItem>
            );
          })}
        </CommandGroup>
      </CommandList>
      <footer className="dialog-foot">
        ↑ ↓ to navigate <span>↵ to remind · Esc to close</span>
      </footer>
    </Command>
  );
}
