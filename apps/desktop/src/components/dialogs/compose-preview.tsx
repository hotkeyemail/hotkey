import { Button, Dialog, Input, Label } from "@hotkey/ui";
import { ArrowUpRightIcon as ArrowUpRight } from "@hotkey/ui/icons";
import { lazy, Suspense, useState } from "react";
import { describeError } from "../../lib/error";
import { useSession, useUpdateDraft } from "../../lib/mail";
import { MarkdownPreview } from "../../lib/markdown-editor/preview";
import { type CommandId, catalog } from "../../lib/shortcuts/core";
import type { DraftPreview_Serialize } from "../../lib/tauri/generated/bindings";
import { useShortcuts } from "../shortcuts/provider";
import { useUiPreferences } from "../ui-preferences";

// The editor library is only needed once someone composes, so it stays out of startup.
const MarkdownEditor = lazy(async () => {
  const module = await import("./markdown-editor");
  return { default: module.MarkdownEditor };
});

/** Shown under the editor. Commands the user has left unbound are omitted. */
const hintedCommands: CommandId[] = [
  "toggleBold",
  "toggleItalic",
  "toggleInlineCode",
  "insertLink",
];

export function ComposePreview() {
  const { session } = useSession();
  const { setOverlay } = useUiPreferences();
  const [initialDraft] = useState(() => session?.draft);
  if (!initialDraft) {
    return (
      <Dialog open title="New message" onClose={() => setOverlay(null)}>
        <p role="alert">Session previews are unavailable. Reload the inbox to reconnect.</p>
      </Dialog>
    );
  }
  return <Composer initialDraft={initialDraft} />;
}

function Composer({ initialDraft }: { initialDraft: DraftPreview_Serialize }) {
  const [draft, setDraft] = useState(initialDraft);
  const [error, setError] = useState("");
  const updateDraft = useUpdateDraft();
  const saving = updateDraft.isPending;
  const { setOverlay } = useUiPreferences();
  async function close() {
    if (saving) {
      return;
    }
    setError("");
    try {
      // The editing buffer stays here until Rust acknowledges the update.
      await updateDraft.mutateAsync(draft);
      setOverlay(null);
    } catch (failure) {
      setError(describeError(failure));
    }
  }
  return (
    <Dialog open title="New message" onClose={() => void close()} className="compose-dialog">
      <div className="compose-fields">
        <Label>
          To
          <Input
            autoFocus
            disabled={saving}
            type="email"
            placeholder="name@example.test"
            value={draft.to}
            onChange={(event) => setDraft({ ...draft, to: event.target.value })}
          />
        </Label>
        <Label>
          Subject
          <Input
            disabled={saving}
            placeholder="A good place to start"
            value={draft.subject}
            onChange={(event) => setDraft({ ...draft, subject: event.target.value })}
          />
        </Label>
        <Suspense fallback={<div className="compose-editor compose-editor-loading">Loading…</div>}>
          <MarkdownEditor
            initialSource={initialDraft.body}
            disabled={saving}
            onChange={(body) => setDraft((current) => ({ ...current, body }))}
          />
        </Suspense>
        <MarkdownPreview source={draft.body} />
        <FormattingHint />
      </div>
      {error && <p role="alert">{error} Your text is still here.</p>}
      <footer className="compose-footer">
        <div>
          <span className="demo-pill">Compose preview</span>
          <p>Text stays for this session. Not saved on quit.</p>
        </div>
        <Button disabled title="Sending is not connected">
          Send <ArrowUpRight />
        </Button>
      </footer>
    </Dialog>
  );
}

function FormattingHint() {
  const shortcuts = useShortcuts();
  const hints = hintedCommands.flatMap((id) => {
    const title = catalog.find((command) => command.id === id)?.title;
    const keys = shortcuts.label(id);
    return title && keys ? [`${title} ${keys}`] : [];
  });
  return <p className="compose-hint">{["Markdown", ...hints].join(" · ")}</p>;
}
