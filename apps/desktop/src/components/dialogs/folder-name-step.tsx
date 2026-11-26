import { Button, Input } from "@hotkey/ui";
import { useId, useState } from "react";
import { describeError } from "../../lib/error";
import { folderNameProblem, MAX_FOLDER_NAME_LENGTH } from "../../lib/folder-actions";

export type FolderTask = (task: () => Promise<void>) => Promise<void>;

type FolderNameStepProps = {
  title: string;
  account?: string;
  originalName?: string;
  details?: string;
  submitLabel: string;
  pendingLabel: string;
  onSubmit: (name: string) => Promise<string | null>;
  back: () => void;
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
  back,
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
    <form
      className="identity-form"
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
    >
      <header>
        <h2>{title}</h2>
        {account && <p>{account}</p>}
        {details && <p>{details}</p>}
      </header>
      <label htmlFor={fieldId}>Name</label>
      <Input
        id={fieldId}
        data-palette-focus
        value={name}
        readOnly={pending}
        maxLength={MAX_FOLDER_NAME_LENGTH}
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
      {error && <p role="alert">{error}</p>}
      <div className="identity-actions">
        <Button type="button" variant="ghost" disabled={pending} onClick={back}>
          Back
        </Button>
        <Button type="submit" disabled={!canSubmit}>
          {pending ? pendingLabel : submitLabel}
        </Button>
      </div>
    </form>
  );
}
