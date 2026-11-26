import { Button, Dialog } from "@hotkey/ui";
import { describeError } from "../../lib/error";
import { deletionOrder } from "../../lib/folder-actions";
import type { FolderNode } from "../../lib/folders";
import type { Account } from "../../lib/tauri/generated/bindings";
import { useDeleteFolderTree } from "./hooks/use-delete-folder-tree";

type DeleteFolderDialogProps = {
  account: Account | undefined;
  node: FolderNode;
  onClose: () => void;
};

/** Confirms deleting a folder, and says plainly that no mail is deleted with it. */
export function DeleteFolderDialog({ account, node, onClose }: DeleteFolderDialogProps) {
  const remove = useDeleteFolderTree();
  const mailboxIds = deletionOrder(node);
  const subfolders = mailboxIds.length - (node.mailbox ? 1 : 0);

  return (
    <Dialog
      open
      title={`Delete ${node.name}?`}
      onClose={() => (remove.isPending ? undefined : onClose())}
    >
      <div className="connect-content account-action">
        <p>
          Its messages are not deleted. They stay in your mail, and a message that is in no other
          folder moves to the Archive.
          {subfolders > 0 &&
            ` ${subfolders === 1 ? "The folder inside it is" : `The ${subfolders} folders inside it are`} deleted too.`}
        </p>
        {remove.isError && <p role="alert">{describeError(remove.error)}</p>}
        <div className="account-card-actions">
          <Button
            variant="destructive"
            disabled={remove.isPending || !account}
            onClick={() =>
              account &&
              remove.mutate({ accountId: account.id, mailboxIds }, { onSuccess: onClose })
            }
          >
            {remove.isPending ? "Deleting…" : "Delete folder"}
          </Button>
          <Button variant="ghost" disabled={remove.isPending} onClick={onClose}>
            Cancel
          </Button>
        </div>
      </div>
    </Dialog>
  );
}
