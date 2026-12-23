import { CommandItem } from "@hotkey/ui";
import { FolderAddIcon, FolderIcon } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import type { FolderChoice } from "../../lib/folder-actions";
import { pickerFolders } from "../../lib/folders";
import { searchBy } from "../../lib/fuzzy";
import { mailboxesQuery } from "../../lib/mailboxes";
import { PaletteCommand } from "../dialogs/palette-command";
import { useCreatedFolders } from "./hooks/use-created-folders";
import { useFolderStep } from "./hooks/use-folder-step";
import { useFolderWorkflow } from "./hooks/use-folder-workflow";
import { FolderNameStep } from "./name-step";
import { StepNotice } from "./step-notice";
import type { PageOf } from "./workflow";

export function CreateAndMoveStep({ page }: { page: PageOf<"folderCreateAndMove"> }) {
  const workflow = useFolderWorkflow();
  const step = useFolderStep(page);
  const unmoved = workflow.unmoved(page);
  if (!unmoved) {
    return <FolderNameStep page={page} />;
  }
  return (
    <PaletteCommand
      label="Retry move"
      icon={<FolderIcon size={20} />}
      input={{ value: unmoved.name, readOnly: true }}
      notice={<StepNotice step={step} runningLabel="Moving…" />}
    >
      <CommandItem
        value="retry-move"
        disabled={step.kind === "running"}
        onSelect={() => void workflow.moveTo(page, unmoved)}
      >
        <FolderIcon />
        <span className="command-description">Retry move</span>
      </CommandItem>
    </PaletteCommand>
  );
}

export function MoveStep({ page }: { page: PageOf<"folderMove"> }) {
  const workflow = useFolderWorkflow();
  const step = useFolderStep(page);
  const created = useCreatedFolders(page.request);
  const mailboxes = useQuery(mailboxesQuery(page.request.accountId));
  const [query, setQuery] = useState("");
  const running = step.kind === "running";
  const listed: FolderChoice[] = pickerFolders(mailboxes.data ?? []);
  const unlisted = created.filter(({ id }) => !listed.some((folder) => folder.id === id));
  const folders = searchBy([...listed, ...unlisted], query, (folder) => folder.name);

  return (
    <PaletteCommand
      label="Move to folder"
      icon={<FolderIcon size={20} />}
      input={{
        placeholder: "Move to folder…",
        value: query,
        readOnly: running,
        onValueChange: setQuery,
      }}
      notice={
        <>
          <StepNotice step={step} runningLabel="Moving…" />
          {mailboxes.isPending && (
            <p className="palette-notice" role="status">
              Loading folders…
            </p>
          )}
          {mailboxes.isSuccess && folders.length === 0 && (
            <p className="palette-notice">
              {query.trim() ? "No matching folders." : "This account has no folders yet."}
            </p>
          )}
          {mailboxes.isError && (
            <p className="palette-notice" role="alert">
              Folders could not be loaded.
            </p>
          )}
        </>
      }
    >
      {folders.map((folder) => (
        <CommandItem
          key={folder.id}
          value={`folder:${folder.id}`}
          disabled={running}
          onSelect={() => void workflow.moveTo(page, folder)}
        >
          <FolderIcon />
          <span className="command-description">{folder.name}</span>
        </CommandItem>
      ))}
      <CommandItem
        value="create-and-move"
        disabled={running}
        onSelect={() => workflow.nameDestination(page)}
      >
        <FolderAddIcon />
        <span className="command-description">Create folder and move…</span>
      </CommandItem>
    </PaletteCommand>
  );
}
