import { CommandItem } from "@hotkey/ui";
import { CheckIcon, FolderIcon } from "@hotkey/ui/icons";
import { useId, useState } from "react";
import { folderNameProblem, MAX_FOLDER_NAME_LENGTH } from "../../lib/folder-actions";
import { PaletteCommand } from "../dialogs/palette-command";
import { useFolderStep } from "./hooks/use-folder-step";
import { useFolderWorkflow } from "./hooks/use-folder-workflow";
import { StepNotice } from "./step-notice";
import { acceptsFolderName, type FolderNamePage } from "./workflow";

type NameStepText = {
  title: string;
  account?: string;
  details?: string;
  submitLabel: string;
  runningLabel: string;
};

function textOf(page: FolderNamePage): NameStepText {
  switch (page.kind) {
    case "folderName":
      return {
        title: page.parent === null ? "New folder" : `New folder inside ${page.parent}`,
        account: page.account.appearance.name,
        submitLabel: "Create folder",
        runningLabel: "Creating…",
      };
    case "folderRename":
      return {
        title: `Rename ${page.node.path}`,
        account: page.account.appearance.name,
        details:
          page.node.children.length > 0 ? "The folders inside it are renamed with it." : undefined,
        submitLabel: "Rename folder",
        runningLabel: "Renaming…",
      };
    case "folderCreateAndMove":
      return {
        title: "Create folder and move",
        submitLabel: "Create and move",
        runningLabel: "Creating and moving…",
      };
  }
}

export function FolderNameStep({ page }: { page: FolderNamePage }) {
  const workflow = useFolderWorkflow();
  const step = useFolderStep(page);
  const fieldId = useId();
  const renaming = page.kind === "folderRename";
  const [name, setName] = useState(renaming ? page.node.name : "");
  const { title, account, details, submitLabel, runningLabel } = textOf(page);
  const problem = folderNameProblem(name);
  const running = step.kind === "running";

  return (
    <PaletteCommand
      label={title}
      icon={<FolderIcon size={20} />}
      input={{
        placeholder: title,
        value: name,
        readOnly: running,
        maxLength: MAX_FOLDER_NAME_LENGTH,
        autoComplete: "off",
        "aria-invalid": problem !== undefined,
        "aria-describedby": problem ? fieldId : undefined,
        onFocus: renaming ? (event) => event.currentTarget.select() : undefined,
        onValueChange: setName,
      }}
      notice={
        <>
          {details && <p className="palette-notice">{details}</p>}
          {problem && (
            <p id={fieldId} className="palette-notice" role="status">
              {problem}
            </p>
          )}
          <StepNotice step={step} runningLabel={runningLabel} />
        </>
      }
    >
      <CommandItem
        value="save-folder-name"
        disabled={running || !acceptsFolderName(page, name)}
        onSelect={() => void workflow.submitName(page, name)}
      >
        <CheckIcon />
        <span className="command-description">
          {submitLabel}
          {account && <small className="command-reason">{account}</small>}
        </span>
      </CommandItem>
    </PaletteCommand>
  );
}
