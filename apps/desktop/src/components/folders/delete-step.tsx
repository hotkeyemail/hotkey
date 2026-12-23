import { CommandItem } from "@hotkey/ui";
import { ChevronLeftIcon, TrashIcon } from "@hotkey/ui/icons";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { useOverlays } from "../dialogs/hooks/use-overlays";
import { PaletteCommand } from "../dialogs/palette-command";
import { useFolderStep } from "./hooks/use-folder-step";
import { useFolderWorkflow } from "./hooks/use-folder-workflow";
import { StepNotice } from "./step-notice";
import { folderDeletion, type PageOf } from "./workflow";

export function DeleteFolderStep({ page }: { page: PageOf<"folderDelete"> }) {
  const overlays = useOverlays();
  const workflow = useFolderWorkflow();
  const step = useFolderStep(page);
  const { accounts } = useAccounts();
  const { subfolders, unavailable } = folderDeletion(page, accounts);
  const running = step.kind === "running";
  const title = `Delete ${page.node.path}?`;
  return (
    <PaletteCommand
      label={title}
      icon={<TrashIcon size={20} />}
      input={{ value: title, readOnly: true }}
      notice={
        <>
          <p className="palette-notice">
            Messages stay in your mail. Messages in no other folder move to Archive.
            {subfolders > 0 &&
              ` This also deletes ${subfolders} nested ${subfolders === 1 ? "folder" : "folders"}.`}
          </p>
          {unavailable && (
            <p className="palette-notice" role="status">
              {unavailable}
            </p>
          )}
          <StepNotice step={step} runningLabel="Deleting…" />
        </>
      }
    >
      <CommandItem value="back" disabled={running} onSelect={overlays.back}>
        <ChevronLeftIcon />
        <span className="command-description">Back</span>
      </CommandItem>
      <CommandItem
        value="delete-folder"
        disabled={unavailable !== undefined || running}
        onSelect={() => void workflow.deleteFolder(page, accounts)}
      >
        <TrashIcon className="remind-remove-icon" />
        <span className="command-description">
          Delete folder<small className="command-reason">{page.account.appearance.name}</small>
        </span>
      </CommandItem>
    </PaletteCommand>
  );
}
