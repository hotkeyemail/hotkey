import {
  Button,
  Command,
  CommandEmpty,
  CommandInput,
  CommandItem,
  CommandList,
  CommandShortcut,
} from "@hotkey/ui";
import { FolderIcon } from "@hotkey/ui/icons";
import { useState } from "react";
import { describeError } from "../../lib/error";
import { deletionOrder, renamedFolders } from "../../lib/folder-actions";
import { searchBy } from "../../lib/fuzzy";
import type { FolderPalettePage } from "../preferences/context";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { AccountMark } from "../shell/account-mark";
import { FolderNameStep, type FolderTask } from "./folder-name-step";
import { folderActionTitles, folderTargetPage } from "./helpers/folder-target-page";
import { useCreateFolder } from "./hooks/use-create-folder";
import { useDeleteFolderTree } from "./hooks/use-delete-folder-tree";
import { useRenameFolderTree } from "./hooks/use-rename-folder-tree";
import { MoveFolderSteps } from "./move-folder-steps";

type FolderPaletteProps = {
  page: FolderPalettePage;
  runTask: FolderTask;
};

export function FolderPalette({ page, runTask }: FolderPaletteProps) {
  const { openPalettePage, backPalettePage, closePalettePage } = useUiPreferences();
  const finish = () => closePalettePage(page);
  switch (page.kind) {
    case "folderAccount":
    case "folderTarget":
      return <FolderChoices page={page} open={(next) => openPalettePage(next, true)} />;
    case "folderName":
    case "folderRename":
      return <NameFolder page={page} back={backPalettePage} finish={finish} runTask={runTask} />;
    case "folderDelete":
      return <DeleteFolder page={page} back={backPalettePage} finish={finish} runTask={runTask} />;
    case "folderMove":
    case "folderCreateAndMove":
      return (
        <MoveFolderSteps page={page} back={backPalettePage} finish={finish} runTask={runTask} />
      );
  }
}

type FolderChoicesProps = {
  page: Extract<FolderPalettePage, { kind: "folderAccount" | "folderTarget" }>;
  open: (page: FolderPalettePage) => void;
};

function FolderChoices({ page, open }: FolderChoicesProps) {
  const [query, setQuery] = useState("");
  const choosingAccount = page.kind === "folderAccount";
  const title = choosingAccount ? "New folder" : folderActionTitles[page.action];
  const accounts = choosingAccount
    ? searchBy(page.accounts, query, (account) => account.appearance.name)
    : [];
  const destinations =
    page.kind === "folderTarget"
      ? searchBy(
          page.destinations,
          query,
          ({ account, node }) => `${node.path} ${account.appearance.name}`,
        )
      : [];
  const preferred =
    choosingAccount && query.trim() === ""
      ? accounts.find((account) => account.id === page.preferredAccountId)
      : undefined;
  const orderedAccounts = preferred
    ? [preferred, ...accounts.filter((account) => account.id !== preferred.id)]
    : accounts;

  return (
    <Command label={title} loop shouldFilter={false}>
      <div className="palette-search">
        <FolderIcon size={20} />
        <CommandInput
          className="h-16 text-base"
          aria-label={choosingAccount ? "Choose an account" : "Find a folder"}
          placeholder={choosingAccount ? "Choose an account…" : "Find a folder…"}
          value={query}
          onValueChange={setQuery}
        />
        <kbd>esc</kbd>
      </div>
      <CommandList>
        <CommandEmpty>
          {choosingAccount ? "No matching accounts." : "No matching folders."}
        </CommandEmpty>
        {orderedAccounts.map((account) => (
          <CommandItem
            key={account.id}
            value={String(account.id)}
            onSelect={() => open({ kind: "folderName", account, parent: null })}
          >
            <AccountMark appearance={account.appearance} providerLabel={account.providerLabel} />
            <span className="command-description">{account.appearance.name}</span>
          </CommandItem>
        ))}
        {page.kind === "folderTarget" &&
          destinations.map(({ account, node }) => (
            <CommandItem
              key={`${account.id}:${node.key}`}
              value={`${account.id}:${node.key}`}
              onSelect={() => open(folderTargetPage(page.action, { account, node }))}
            >
              <FolderIcon />
              <span className="command-description">{node.path}</span>
              <CommandShortcut>{account.appearance.name}</CommandShortcut>
            </CommandItem>
          ))}
      </CommandList>
    </Command>
  );
}

type FolderOperationProps<Kind extends FolderPalettePage["kind"]> = {
  page: Extract<FolderPalettePage, { kind: Kind }>;
  back: () => void;
  finish: () => void;
  runTask: FolderTask;
};

function NameFolder({
  page,
  back,
  finish,
  runTask,
}: FolderOperationProps<"folderName" | "folderRename">) {
  const create = useCreateFolder();
  const rename = useRenameFolderTree();
  const renaming = page.kind === "folderRename";
  const title = renaming
    ? `Rename ${page.node.path}`
    : page.parent
      ? `New folder inside ${page.parent}`
      : "New folder";
  async function submit(name: string) {
    if (page.kind === "folderName") {
      await create.mutateAsync({
        accountId: page.account.id,
        name: page.parent ? `${page.parent}/${name}` : name,
      });
    } else {
      await rename.mutateAsync({
        accountId: page.account.id,
        changes: renamedFolders(page.node, name),
      });
    }
    finish();
    return null;
  }

  return (
    <FolderNameStep
      title={title}
      account={page.account.appearance.name}
      originalName={renaming ? page.node.name : undefined}
      details={
        renaming && page.node.children.length > 0
          ? "The folders inside it are renamed with it."
          : undefined
      }
      submitLabel={renaming ? "Rename" : "Create"}
      pendingLabel={renaming ? "Renaming…" : "Creating…"}
      onSubmit={submit}
      back={back}
      runTask={runTask}
    />
  );
}

function DeleteFolder({ page, back, finish, runTask }: FolderOperationProps<"folderDelete">) {
  const remove = useDeleteFolderTree();
  const mailboxIds = deletionOrder(page.node);
  const subfolders = mailboxIds.length - (page.node.mailbox ? 1 : 0);
  function submit() {
    void runTask(async () => {
      await remove
        .mutateAsync({ accountId: page.account.id, mailboxIds })
        .then(finish, () => undefined);
    });
  }

  return (
    <div className="identity-form">
      <header>
        <h2>Delete {page.node.path}?</h2>
        <p>{page.account.appearance.name}</p>
      </header>
      <p>Messages stay in your mail. Messages in no other folder move to Archive.</p>
      {subfolders > 0 && <p>Subfolders to be deleted: {subfolders}</p>}
      {remove.isError && <p role="alert">{describeError(remove.error)}</p>}
      <div className="identity-actions">
        <Button data-palette-focus variant="ghost" disabled={remove.isPending} onClick={back}>
          Back
        </Button>
        <Button variant="destructive" aria-disabled={remove.isPending} onClick={submit}>
          {remove.isPending ? "Deleting…" : "Delete folder"}
        </Button>
      </div>
    </div>
  );
}
