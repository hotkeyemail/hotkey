import { CommandEmpty, CommandItem, CommandShortcut } from "@hotkey/ui";
import { FolderIcon } from "@hotkey/ui/icons";
import { useState } from "react";
import { searchBy } from "../../lib/fuzzy";
import type { FolderAction } from "../../lib/shortcuts";
import { PaletteCommand } from "../dialogs/palette-command";
import { AccountMark } from "../shell/account-mark";
import { useFolderWorkflow } from "./hooks/use-folder-workflow";
import type { PageOf } from "./workflow";

const actionTitles: Record<FolderAction, string> = {
  createSubfolder: "New subfolder",
  renameFolder: "Rename folder",
  deleteFolder: "Delete folder",
};

export function ChooseAccountStep({ page }: { page: PageOf<"folderAccount"> }) {
  const workflow = useFolderWorkflow();
  const [query, setQuery] = useState("");
  return (
    <PaletteCommand
      label="New folder"
      icon={<FolderIcon size={20} />}
      input={{
        "aria-label": "Choose an account",
        placeholder: "Choose an account…",
        value: query,
        onValueChange: setQuery,
      }}
    >
      <CommandEmpty>No matching accounts.</CommandEmpty>
      {searchBy(page.accounts, query, ({ appearance }) => appearance.name).map((account) => (
        <CommandItem
          key={account.id}
          value={String(account.id)}
          onSelect={() => workflow.chooseAccount(account)}
        >
          <AccountMark appearance={account.appearance} providerLabel={account.providerLabel} />
          <span className="command-description">{account.appearance.name}</span>
        </CommandItem>
      ))}
    </PaletteCommand>
  );
}

export function ChooseFolderStep({ page }: { page: PageOf<"folderTarget"> }) {
  const workflow = useFolderWorkflow();
  const [query, setQuery] = useState("");
  const destinations = searchBy(
    page.destinations,
    query,
    ({ account, node }) => `${node.path} ${account.appearance.name}`,
  );
  return (
    <PaletteCommand
      label={actionTitles[page.action]}
      icon={<FolderIcon size={20} />}
      input={{
        "aria-label": "Find a folder",
        placeholder: "Find a folder…",
        value: query,
        onValueChange: setQuery,
      }}
    >
      <CommandEmpty>No matching folders.</CommandEmpty>
      {destinations.map((destination) => {
        const { account, node } = destination;
        return (
          <CommandItem
            key={`${account.id}:${node.key}`}
            value={`${account.id}:${node.key}`}
            onSelect={() => workflow.chooseFolder(page.action, destination)}
          >
            <FolderIcon />
            <span className="command-description">{node.path}</span>
            <CommandShortcut>{account.appearance.name}</CommandShortcut>
          </CommandItem>
        );
      })}
    </PaletteCommand>
  );
}
