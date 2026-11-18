import { Button, Dialog, Input, Label } from "@hotkey/ui";
import { ArrowUpRightIcon as ArrowUpRight } from "@hotkey/ui/icons";
import { useState } from "react";
import { describeError } from "../../lib/error";
import { useSession, useUpdateDraft } from "../../lib/mail";
import type { DraftPreview_Serialize } from "../../lib/tauri/generated/bindings";
import { useUiPreferences } from "../ui-preferences";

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
        <textarea
          aria-label="Message body"
          disabled={saving}
          placeholder="Write something thoughtful…"
          value={draft.body}
          onChange={(event) => setDraft({ ...draft, body: event.target.value })}
        />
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
