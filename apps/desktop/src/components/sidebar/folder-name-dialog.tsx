import {
  Button,
  Dialog,
  Input,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
} from "@hotkey/ui";
import { useId, useState } from "react";
import { describeError } from "../../lib/error";
import {
  folderNameProblem,
  MAX_FOLDER_NAME_LENGTH,
  renamedFolders,
} from "../../lib/folder-actions";
import type { FolderNode } from "../../lib/folders";
import type { Account } from "../../lib/tauri/generated/bindings";
import { AccountMark } from "../shell/account-mark";
import { useCreateFolder } from "./hooks/use-create-folder";
import { useRenameFolderTree } from "./hooks/use-rename-folder-tree";

type FolderNameDialogProps =
  | {
      kind: "create";
      /** The accounts a folder can be made in: one under a single account, several under All. */
      accounts: Account[];
      /** The path of the folder this one goes inside, or `null` for the top level. */
      parent: string | null;
      defaultAccountId: number | null | undefined;
      onClose: () => void;
    }
  | { kind: "rename"; account: Account; node: FolderNode; onClose: () => void };

/**
 * One dialog to name a folder, whether it is new, a subfolder or being renamed. The provider
 * decides whether a name is acceptable, so a refusal shows here and keeps the text.
 */
export function FolderNameDialog(props: FolderNameDialogProps) {
  const create = useCreateFolder();
  const rename = useRenameFolderTree();
  const renaming = props.kind === "rename";
  const [name, setName] = useState(renaming ? props.node.name : "");
  const [accountId, setAccountId] = useState(
    props.kind === "create"
      ? (props.accounts.find((account) => account.id === props.defaultAccountId)?.id ??
          props.accounts[0]?.id)
      : props.account.id,
  );
  const fieldId = useId();
  const pending = create.isPending || rename.isPending;
  const failure = create.error ?? rename.error;
  const trimmed = name.trim();
  const unchanged = props.kind === "rename" && trimmed === props.node.name;
  const problem = folderNameProblem(trimmed);
  const parent = props.kind === "create" ? props.parent : null;
  const title = renaming
    ? `Rename ${props.node.name}`
    : parent === null
      ? "New folder"
      : `New folder inside ${parent}`;

  function submit() {
    if (trimmed === "" || unchanged || problem || pending || accountId === undefined) {
      return;
    }
    if (props.kind === "rename") {
      rename.mutate(
        { accountId: props.account.id, changes: renamedFolders(props.node, trimmed) },
        { onSuccess: props.onClose },
      );
    } else {
      create.mutate(
        { accountId, name: parent === null ? trimmed : `${parent}/${trimmed}` },
        { onSuccess: props.onClose },
      );
    }
  }

  const chosen = props.kind === "create" ? props.accounts.find((a) => a.id === accountId) : null;
  return (
    <Dialog
      open
      title={title}
      hideHeader
      className="folder-dialog"
      onClose={() => (pending ? undefined : props.onClose())}
    >
      <form
        className="identity-form"
        onSubmit={(event) => {
          event.preventDefault();
          submit();
        }}
      >
        <header>
          <h2>{title}</h2>
          {renaming && props.node.children.length > 0 && (
            <p>The folders inside it are renamed with it.</p>
          )}
        </header>
        <label htmlFor={fieldId}>Name</label>
        <Input
          id={fieldId}
          value={name}
          maxLength={MAX_FOLDER_NAME_LENGTH}
          disabled={pending}
          autoComplete="off"
          aria-invalid={problem !== undefined}
          aria-describedby={problem ? `${fieldId}-problem` : undefined}
          onFocus={(event) => event.currentTarget.select()}
          onChange={(event) => setName(event.target.value)}
        />
        {problem && (
          <p id={`${fieldId}-problem`} className="field-problem" aria-live="polite">
            {problem}
          </p>
        )}
        {props.kind === "create" && props.accounts.length > 1 && (
          <>
            <span className="identity-label" id={`${fieldId}-account`}>
              Account
            </span>
            <Select
              value={String(accountId)}
              onValueChange={(next) => next !== null && setAccountId(Number(next))}
            >
              <SelectTrigger
                aria-labelledby={`${fieldId}-account`}
                className="folder-dialog-account"
              >
                {chosen && (
                  <>
                    <AccountMark
                      appearance={chosen.appearance}
                      providerLabel={chosen.providerLabel}
                    />
                    <span>{chosen.appearance.name}</span>
                  </>
                )}
              </SelectTrigger>
              <SelectContent alignItemWithTrigger={false}>
                {props.accounts.map((item) => (
                  <SelectItem key={item.id} value={String(item.id)}>
                    <AccountMark appearance={item.appearance} providerLabel={item.providerLabel} />
                    <span>{item.appearance.name}</span>
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </>
        )}
        {failure && <p role="alert">{describeError(failure)}</p>}
        <div className="identity-actions">
          <Button type="button" variant="ghost" disabled={pending} onClick={props.onClose}>
            Cancel
          </Button>
          <Button type="submit" disabled={trimmed === "" || unchanged || !!problem || pending}>
            {renaming ? (pending ? "Renaming…" : "Rename") : pending ? "Creating…" : "Create"}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
