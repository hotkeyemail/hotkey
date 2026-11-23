import { Select, SelectContent, SelectItem, SelectTrigger } from "@hotkey/ui";
import { useRef, useState } from "react";
import { describeError } from "../../lib/error";
import { MAX_FOLDER_NAME_LENGTH, useCreateFolder } from "../../lib/folder-actions";
import type { Account } from "../../lib/tauri/generated/bindings";
import { AccountMark } from "../account-mark";

type NewFolderRowProps = {
  /** The accounts a folder can be made in: one under a single account, all under All Accounts. */
  accounts: Account[];
  /** The path of the folder this one goes inside, or `null` for the top level. */
  parent: string | null;
  defaultAccountId: number | null | undefined;
  onDone: () => void;
};

/**
 * An inline field at the top of the folders list. Enter creates the folder, Escape cancels. Rust
 * asks the provider first, so a refusal (a taken or unusable name) shows here and keeps the text.
 */
export function NewFolderRow({ accounts, parent, defaultAccountId, onDone }: NewFolderRowProps) {
  const create = useCreateFolder();
  const [name, setName] = useState("");
  const [accountId, setAccountId] = useState(
    accounts.find((account) => account.id === defaultAccountId)?.id ?? accounts[0]?.id,
  );
  const input = useRef<HTMLInputElement>(null);
  const account = accounts.find((item) => item.id === accountId);
  const offline = account?.canOrganize === false;

  function submit() {
    const trimmed = name.trim();
    if (trimmed === "" || accountId === undefined) {
      return;
    }
    create.mutate(
      { accountId, name: parent === null ? trimmed : `${parent}/${trimmed}` },
      { onSuccess: onDone },
    );
  }

  return (
    <form
      className="new-folder"
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
    >
      <div className="new-folder-fields">
        <input
          ref={input}
          // biome-ignore lint/a11y/noAutofocus: the field was just asked for, so it takes focus
          autoFocus
          aria-label={parent === null ? "New folder name" : `New folder inside ${parent}`}
          placeholder={parent === null ? "Folder name" : `Inside ${parent}`}
          maxLength={MAX_FOLDER_NAME_LENGTH}
          value={name}
          disabled={create.isPending}
          onChange={(event) => setName(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Escape") {
              event.stopPropagation();
              onDone();
            }
          }}
        />
        {accounts.length > 1 && (
          <Select
            value={String(accountId)}
            onValueChange={(next) => next !== null && setAccountId(Number(next))}
          >
            <SelectTrigger aria-label="Create in" size="sm" className="new-folder-account">
              {account && (
                <AccountMark
                  appearance={account.appearance}
                  providerLabel={account.providerLabel}
                />
              )}
            </SelectTrigger>
            <SelectContent alignItemWithTrigger={false}>
              {accounts.map((item) => (
                <SelectItem key={item.id} value={String(item.id)}>
                  <AccountMark appearance={item.appearance} providerLabel={item.providerLabel} />
                  <span>{item.appearance.name}</span>
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
      </div>
      {create.isError && (
        <p className="new-folder-error" role="alert">
          {describeError(create.error)}
        </p>
      )}
      {offline && <p className="new-folder-error">This account cannot change folders.</p>}
    </form>
  );
}
