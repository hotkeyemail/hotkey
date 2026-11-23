import { Button, Dialog } from "@hotkey/ui";
import { type FormEvent, useState } from "react";
import { MAX_FOLDER_NAME_LENGTH } from "../../lib/folder-actions";
import { searchBy } from "../../lib/folders";
import type { Mailbox_Serialize } from "../../lib/tauri/generated/bindings";

type FolderPickerProps = {
  /** The account's own folders, as Rust lists them. */
  folders: Mailbox_Serialize[];
  /** Rust is still recording the last change; moving waits for it. */
  busy: boolean;
  /** Moves the conversation into the folder. */
  onMove: (folder: Mailbox_Serialize) => void;
  /** Creates a folder and moves the message into it. Resolves to an error message, or null. */
  onCreate: (name: string) => Promise<string | null>;
  onClose: () => void;
};

/**
 * Moves the selected conversation into one of the account's folders, or into a new one. Folders
 * are listed by full path (`Clients/Acme`) and found by typing any part of it. Where the move
 * leaves the message is the provider's business: the interface only moves it.
 */
export function FolderPicker({ folders, busy, onMove, onCreate, onClose }: FolderPickerProps) {
  const [filter, setFilter] = useState("");
  const shown = searchBy(folders, filter, (folder) => folder.name);
  const [newName, setNewName] = useState("");
  const [creating, setCreating] = useState(false);
  const [createError, setCreateError] = useState<string | null>(null);

  async function createFolder(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (creating || newName.trim() === "") {
      return;
    }
    setCreating(true);
    setCreateError(null);
    const failure = await onCreate(newName);
    setCreating(false);
    setCreateError(failure);
    if (failure === null) {
      onClose();
    }
  }

  return (
    <Dialog open title="Move to folder" onClose={onClose} className="label-dialog">
      {folders.length > 0 && (
        <input
          className="label-filter"
          value={filter}
          placeholder="Find a folder"
          aria-label="Find a folder"
          autoComplete="off"
          onChange={(event) => setFilter(event.target.value)}
        />
      )}
      {folders.length === 0 && <p className="label-empty">This account has no folders yet.</p>}
      {folders.length > 0 && shown.length === 0 && (
        <p className="label-empty">No folder matches.</p>
      )}
      <ul className="label-list" aria-busy={busy} aria-label="Folders to move to">
        {shown.map((folder) => (
          <li key={folder.id}>
            <button
              type="button"
              className="label-move"
              disabled={busy}
              onClick={() => {
                onMove(folder);
                onClose();
              }}
            >
              {folder.name}
            </button>
          </li>
        ))}
      </ul>
      <form className="label-create" onSubmit={(event) => void createFolder(event)}>
        <label htmlFor="new-folder-name" className="sr-only">
          New folder name
        </label>
        <input
          id="new-folder-name"
          value={newName}
          maxLength={MAX_FOLDER_NAME_LENGTH}
          placeholder="New folder"
          autoComplete="off"
          aria-describedby={createError ? "new-folder-error" : undefined}
          onChange={(event) => setNewName(event.target.value)}
        />
        <Button
          type="submit"
          variant="outline"
          size="sm"
          disabled={creating || busy || newName.trim() === ""}
        >
          {creating ? "Creating…" : "Create and move"}
        </Button>
        {createError && (
          <p id="new-folder-error" role="alert">
            {createError}
          </p>
        )}
      </form>
    </Dialog>
  );
}
