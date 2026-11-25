import { catalog } from "../../lib/shortcuts/core";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";

export function ShortcutHelp() {
  const shortcuts = useShortcuts();
  return (
    <div className="shortcut-content">
      <p className="muted">
        {shortcuts.config.preset === "outlook" ? "Outlook desktop (Mac)" : shortcuts.config.preset}{" "}
        preset ·{" "}
        {shortcuts.config.singleKeys
          ? "Single-character shortcuts enabled"
          : "Single-character shortcuts disabled"}
      </p>
      {catalog.map((command) => (
        <div className="shortcut-row" key={command.id}>
          <span>
            {command.title}
            <small className="command-reason">
              {shortcuts.unavailable(command.id) ?? command.contexts.join(", ")}
            </small>
          </span>
          <kbd>{shortcuts.label(command.id) || "Unbound"}</kbd>
        </div>
      ))}
      <div className="shortcut-row">
        <span>Close dialog (native)</span>
        <kbd>Esc</kbd>
      </div>
      <p className="fine-print">
        Single-character shortcuts pause while typing. Customize bindings in Settings → Shortcuts.
        Presets cover supported Hotkey workflows; they are not exact product emulations.
      </p>
    </div>
  );
}
