import { catalog } from "../../lib/shortcuts";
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
      {catalog.map(({ id, contexts }) => {
        const command = shortcuts.describe(id);
        return (
          <div className="shortcut-row" key={id}>
            <span>
              {command.catalogTitle}
              <small className="command-reason">{command.unavailable ?? contexts.join(", ")}</small>
            </span>
            <kbd>{command.keys || "Unbound"}</kbd>
          </div>
        );
      })}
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
