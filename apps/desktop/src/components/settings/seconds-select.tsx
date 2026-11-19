import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@hotkey/ui";
import type { SecondsOption } from "../../lib/preferences";

type SecondsSelectProps = {
  label: string;
  options: SecondsOption[];
  value: number;
  onChange: (seconds: number) => void;
};

/** A choice among durations; the options already respect the limits Rust enforces. */
export function SecondsSelect({ label, options, value, onChange }: SecondsSelectProps) {
  return (
    <Select
      items={options}
      value={value}
      onValueChange={(seconds) => {
        if (seconds !== null) {
          onChange(seconds);
        }
      }}
    >
      <SelectTrigger aria-label={label}>
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        {options.map((option) => (
          <SelectItem key={option.value} value={option.value}>
            {option.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
