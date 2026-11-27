import { CommandItem } from "@hotkey/ui";
import { CheckIcon, FolderIcon } from "@hotkey/ui/icons";
import { useId, useState } from "react";
import { describeError } from "../../lib/error";
import { folderNameProblem, MAX_FOLDER_NAME_LENGTH } from "../../lib/folder-actions";
import { PaletteCommand } from "./palette-command";

export type FolderTask = (task: () => Promise<void>) => Promise<void>;

type FolderNameStepProps = {
  title: string;
  account?: string;
  originalName?: string;
  details?: string;
  submitLabel: string;
  pendingLabel: string;
  onSubmit: (name: string) => Promise<string | null>;
  runTask: FolderTask;
};

export function FolderNameStep({
  title,
  account,
  originalName,
  details,
  submitLabel,
  pendingLabel,
  onSubmit,
  runTask,
}: FolderNameStepProps) {
  const fieldId = useId();
  const [name, setName] = useState(originalName ?? "");
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const trimmed = name.trim();
  const problem = folderNameProblem(trimmed);
  const canSubmit = !pending && trimmed !== "" && trimmed !== originalName && !problem;

  function submit() {
    if (!canSubmit) {
      return;
    }
    void runTask(async () => {
      setPending(true);
      setError(null);
      try {
        setError((await onSubmit(trimmed)) ?? null);
      } catch (failure) {
        setError(describeError(failure));
      } finally {
        setPending(false);
      }
    });
  }

  return (
    <PaletteCommand
      label={title}
      icon={<FolderIcon size={20} />}
      input={{
        placeholder: title,
        value: name,
        readOnly: pending,
        maxLength: MAX_FOLDER_NAME_LENGTH,
        autoComplete: "off",
        "aria-invalid": problem !== undefined,
        "aria-describedby": problem ? fieldId : undefined,
        onFocus: originalName === undefined ? undefined : (event) => event.currentTarget.select(),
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
          {error && (
            <p className="palette-notice" role="alert">
              {error}
            </p>
          )}
          {pending && (
            <p className="palette-notice" role="status">
              {pendingLabel}
            </p>
          )}
        </>
      }
    >
      <CommandItem value="save-folder-name" disabled={!canSubmit} onSelect={submit}>
        <CheckIcon />
        <span className="command-description">
          {submitLabel}
          {account && <small className="command-reason">{account}</small>}
        </span>
      </CommandItem>
    </PaletteCommand>
  );
}
