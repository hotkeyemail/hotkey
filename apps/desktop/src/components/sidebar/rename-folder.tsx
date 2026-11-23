import { useState } from "react";
import { describeError } from "../../lib/error";
import {
  MAX_FOLDER_NAME_LENGTH,
  renamedFolders,
  useRenameFolderTree,
} from "../../lib/folder-actions";
import type { FolderNode } from "../../lib/folders";
import type { Account } from "../../lib/tauri/generated/bindings";

type RenameFolderRowProps = {
  account: Account;
  node: FolderNode;
  depth: number;
  onDone: () => void;
};

/**
 * Renames a folder in place: Enter saves, Escape cancels. The folders below it are renamed with
 * it so the tree stays together. A refusal shows here and keeps the text.
 */
export function RenameFolderRow({ account, node, depth, onDone }: RenameFolderRowProps) {
  const rename = useRenameFolderTree();
  const [name, setName] = useState(node.name);

  function submit() {
    const trimmed = name.trim();
    if (trimmed === "" || trimmed === node.name) {
      onDone();
      return;
    }
    rename.mutate(
      { accountId: account.id, changes: renamedFolders(node, trimmed) },
      { onSuccess: onDone },
    );
  }

  return (
    <form
      className="rename-folder"
      style={{ "--folder-depth": depth } as React.CSSProperties}
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
    >
      <input
        // biome-ignore lint/a11y/noAutofocus: the field was just asked for, so it takes focus
        autoFocus
        aria-label={`New name for ${node.name}`}
        value={name}
        maxLength={MAX_FOLDER_NAME_LENGTH}
        disabled={rename.isPending}
        onFocus={(event) => event.currentTarget.select()}
        onChange={(event) => setName(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            event.stopPropagation();
            onDone();
          }
        }}
        onBlur={() => {
          if (!rename.isPending && !rename.isError) {
            onDone();
          }
        }}
      />
      {rename.isError && (
        <p className="new-folder-error" role="alert">
          {describeError(rename.error)}
        </p>
      )}
    </form>
  );
}
