import { Kbd } from "@hotkey/ui";

type ShortcutKeysProps = {
  label: string;
};

export function ShortcutKeys({ label }: ShortcutKeysProps) {
  const [binding] = label.split(" / ");
  if (!binding) {
    return null;
  }
  const keys = binding.split(" then ").flatMap((stroke) => stroke.split(" + "));
  return (
    <span className="shortcut-keys">
      {keys.map((key, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: A binding may repeat a key, and the list never reorders.
        <Kbd key={`${key}-${index}`}>{key}</Kbd>
      ))}
    </span>
  );
}
