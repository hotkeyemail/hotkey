import { Button, Dialog } from "@hotkey/ui";
import { useQuery } from "@tanstack/react-query";
import { type FormEvent, useState } from "react";
import { describeError } from "../../lib/error";
import {
  MAX_LABEL_NAME_LENGTH,
  useCreateLabel,
  useDeleteLabel,
  useRenameLabel,
} from "../../lib/labels";
import { useAccounts } from "../../lib/mail";
import { mailboxesQuery, mailboxNavigation } from "../../lib/mailboxes";
import type { Account, Mailbox_Serialize } from "../../lib/tauri/generated/bindings";

/** Labels of every account that has them, with create, rename and delete. */
export function LabelSettings() {
  const { accounts, error } = useAccounts();
  const labelAccounts = accounts.filter((account) => account.supportsLabels);

  return (
    <div className="settings-group">
      {error && <p role="alert">{error}</p>}
      {labelAccounts.length === 0 && (
        <p>None of your accounts has labels. Gmail accounts do; folder accounts do not yet.</p>
      )}
      {labelAccounts.map((account) => (
        <AccountLabels key={account.id} account={account} />
      ))}
    </div>
  );
}

function AccountLabels({ account }: { account: Account }) {
  const mailboxes = useQuery(mailboxesQuery(account.id));
  const labels = mailboxNavigation(mailboxes.data ?? []).labels;
  const [deleting, setDeleting] = useState<Mailbox_Serialize | null>(null);

  return (
    <section aria-label={`Labels of ${account.label}`}>
      <div className="group-heading">
        <h3>{account.label}</h3>
      </div>
      {mailboxes.isPending && <p role="status">Loading labels…</p>}
      {mailboxes.isError && <p role="alert">{describeError(mailboxes.error)}</p>}
      {mailboxes.isSuccess && labels.length === 0 && <p>No labels yet.</p>}
      <ul className="label-manager">
        {labels.map((label) => (
          <LabelRow
            key={label.id}
            accountId={account.id}
            label={label}
            onDelete={() => setDeleting(label)}
          />
        ))}
      </ul>
      <CreateLabelForm accountId={account.id} />
      {deleting && (
        <DeleteLabelDialog
          accountId={account.id}
          label={deleting}
          onClose={() => setDeleting(null)}
        />
      )}
    </section>
  );
}

function CreateLabelForm({ accountId }: { accountId: number }) {
  const create = useCreateLabel();
  const [name, setName] = useState("");

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (create.isPending || name.trim() === "") {
      return;
    }
    create.mutate({ accountId, name }, { onSuccess: () => setName("") });
  }

  return (
    <form className="label-create" onSubmit={submit}>
      <label htmlFor={`new-label-${accountId}`} className="sr-only">
        New label name
      </label>
      <input
        id={`new-label-${accountId}`}
        value={name}
        maxLength={MAX_LABEL_NAME_LENGTH}
        placeholder="New label"
        autoComplete="off"
        onChange={(event) => setName(event.target.value)}
      />
      <Button
        type="submit"
        variant="outline"
        size="sm"
        disabled={create.isPending || name.trim() === ""}
      >
        {create.isPending ? "Creating…" : "Create label"}
      </Button>
      {create.isError && <p role="alert">{describeError(create.error)}</p>}
    </form>
  );
}

type LabelRowProps = {
  accountId: number;
  label: Mailbox_Serialize;
  onDelete: () => void;
};

function LabelRow({ accountId, label, onDelete }: LabelRowProps) {
  const rename = useRenameLabel();
  const [editedName, setEditedName] = useState<string | null>(null);

  function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (editedName === null || rename.isPending) {
      return;
    }
    if (editedName.trim() === label.name) {
      setEditedName(null);
      return;
    }
    rename.mutate(
      { accountId, mailboxId: label.id, name: editedName },
      { onSuccess: () => setEditedName(null) },
    );
  }

  if (editedName === null) {
    return (
      <li>
        <span className="label-name">{label.name}</span>
        <div className="account-card-actions">
          <Button
            variant="outline"
            size="sm"
            aria-label={`Rename ${label.name}`}
            onClick={() => {
              rename.reset();
              setEditedName(label.name);
            }}
          >
            Rename
          </Button>
          <Button variant="ghost" size="sm" aria-label={`Delete ${label.name}`} onClick={onDelete}>
            Delete
          </Button>
        </div>
      </li>
    );
  }

  return (
    <li>
      <form className="label-rename" onSubmit={save}>
        <label htmlFor={`rename-label-${label.id}`} className="sr-only">
          Name for {label.name}
        </label>
        <input
          id={`rename-label-${label.id}`}
          value={editedName}
          maxLength={MAX_LABEL_NAME_LENGTH}
          autoComplete="off"
          // The person just chose to rename, so the field is where they expect to type.
          // biome-ignore lint/a11y/noAutofocus: focus follows the Rename button that was activated.
          autoFocus
          onChange={(event) => setEditedName(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Escape") {
              setEditedName(null);
            }
          }}
        />
        <Button type="submit" size="sm" disabled={rename.isPending || editedName.trim() === ""}>
          {rename.isPending ? "Saving…" : "Save"}
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="sm"
          disabled={rename.isPending}
          onClick={() => setEditedName(null)}
        >
          Cancel
        </Button>
        {rename.isError && <p role="alert">{describeError(rename.error)}</p>}
      </form>
    </li>
  );
}

type DeleteLabelDialogProps = {
  accountId: number;
  label: Mailbox_Serialize;
  onClose: () => void;
};

/** Confirms deleting a label, and says what stays: every message that carried it. */
function DeleteLabelDialog({ accountId, label, onClose }: DeleteLabelDialogProps) {
  const remove = useDeleteLabel();

  function close() {
    // A request in flight cannot be taken back, so the dialog waits for its result.
    if (!remove.isPending) {
      onClose();
    }
  }

  function confirm() {
    remove.mutate({ accountId, mailboxId: label.id }, { onSuccess: onClose });
  }

  return (
    <Dialog open title={`Delete the label ${label.name}?`} onClose={close}>
      <div className="connect-content account-action">
        <p>
          Your messages are not deleted. They keep existing in your account and only lose this
          label.
        </p>
        <p>The label is also removed from Gmail, so other devices and apps lose it too.</p>
        {remove.isError && <p role="alert">{describeError(remove.error)}</p>}
        <div className="account-card-actions">
          <Button variant="outline" disabled={remove.isPending} onClick={close}>
            Cancel
          </Button>
          <Button disabled={remove.isPending} onClick={confirm}>
            {remove.isPending ? "Deleting…" : "Delete label"}
          </Button>
        </div>
      </div>
    </Dialog>
  );
}
