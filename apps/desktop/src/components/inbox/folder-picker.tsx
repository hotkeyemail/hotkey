import { Button, Dialog, Input } from "@hotkey/ui";
import { type FormEvent, useState } from "react";
import {
  type FolderChoice,
  type FolderCreation,
  folderNameProblem,
  MAX_FOLDER_NAME_LENGTH,
} from "../../lib/folder-actions";
import { searchBy } from "../../lib/folders";
import type { Mailbox_Serialize } from "../../lib/tauri/generated/bindings";

type FolderPickerProps = {
  /** The account's own folders, as Rust lists them. */
  folders: Mailbox_Serialize[];
  /** Rust is still recording the last change; moving waits for it. */
  busy: boolean;
  /** Moves the conversation into the folder. */
  onMove: (folder: FolderChoice) => Promise<boolean>;
  /** Creates a folder, waits for movement, and retains the created ID on a move failure. */
  onCreate: (name: string) => Promise<FolderCreation>;
  onClose: () => void;
};

/**
 * Moves the selected conversation into one of the account's folders, or into a new one. Folders
 * are listed by full path (`Clients/Acme`) and found by typing any part of it. Where the move
 * leaves the message is the provider's business: the interface only moves it.
 */
export function FolderPicker({ folders, busy, onMove, onCreate, onClose }: FolderPickerProps) {
  const [filter, setFilter] = useState("");
  const [createdFolder, setCreatedFolder] = useState<FolderChoice | null>(null);
  const choices =
    createdFolder && !folders.some((folder) => folder.id === createdFolder.id)
      ? [...folders, createdFolder]
      : folders;
  const shown = searchBy(choices, filter, (folder) => folder.name);
  const [newName, setNewName] = useState("");
  const [creating, setCreating] = useState(false);
  const [moving, setMoving] = useState(false);
  const pending = busy || creating || moving;
  const [createError, setCreateError] = useState<string | null>(null);
  const nameProblem = folderNameProblem(newName);

  async function createFolder(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (pending || newName.trim() === "" || nameProblem) {
      return;
    }
    setCreating(true);
    setCreateError(null);
    const result = await onCreate(newName);
    setCreating(false);
    setCreateError(result.error);
    setCreatedFolder(result.folder);
    if (result.error === null) {
      onClose();
    }
  }

  async function moveFolder(folder: FolderChoice) {
    if (pending) {
      return;
    }
    setMoving(true);
    const moved = await onMove(folder);
    setMoving(false);
    if (moved) {
      onClose();
    } else {
      setCreateError("The conversation could not be moved. Try again.");
    }
  }

  return (
    <Dialog
      open
      title="Move to folder"
      onClose={() => {
        if (!pending) {
          onClose();
        }
      }}
      className="label-dialog"
    >
      {choices.length > 0 && (
        <Input
          className="label-filter"
          value={filter}
          disabled={pending}
          placeholder="Find a folder"
          aria-label="Find a folder"
          autoComplete="off"
          onChange={(event) => setFilter(event.target.value)}
        />
      )}
      {choices.length === 0 && <p className="label-empty">This account has no folders yet.</p>}
      {choices.length > 0 && shown.length === 0 && (
        <p className="label-empty">No folder matches.</p>
      )}
      <ul className="label-list" aria-busy={pending} aria-label="Folders to move to">
        {shown.map((folder) => (
          <li key={folder.id}>
            <button
              type="button"
              className="label-move"
              disabled={pending}
              onClick={() => void moveFolder(folder)}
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
        <Input
          id="new-folder-name"
          value={newName}
          disabled={pending}
          maxLength={MAX_FOLDER_NAME_LENGTH}
          placeholder="New folder"
          autoComplete="off"
          aria-invalid={nameProblem !== undefined}
          aria-describedby={
            nameProblem ? "new-folder-problem" : createError ? "new-folder-error" : undefined
          }
          onChange={(event) => setNewName(event.target.value)}
        />
        <Button
          type="submit"
          variant="outline"
          disabled={pending || newName.trim() === "" || !!nameProblem}
        >
          {creating ? "Creating…" : "Create and move"}
        </Button>
        {nameProblem && (
          <p id="new-folder-problem" className="field-problem" aria-live="polite">
            {nameProblem}
          </p>
        )}
        {createError && (
          <p id="new-folder-error" role="alert">
            {createError}
          </p>
        )}
      </form>
    </Dialog>
  );
}
