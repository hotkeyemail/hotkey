import { Button, Dialog } from "@hotkey/ui";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useMemo, useRef, useState } from "react";
import { describeError } from "../../lib/error";
import {
  hiddenLabels,
  isOwnLabel,
  isShownByDefault,
  pickerLabels,
  setLabelVisibility,
  systemFolders,
  systemFolderTitle,
  visibilityChoices,
} from "../../lib/folders";
import {
  MAX_LABEL_NAME_LENGTH,
  useCreateLabel,
  useDeleteLabel,
  useRenameLabel,
} from "../../lib/labels";
import { useAccounts } from "../../lib/mail";
import { mailboxesQuery } from "../../lib/mailboxes";
import type { Account, Mailbox_Serialize } from "../../lib/tauri/generated/bindings";
import { useUiPreferences } from "../ui-preferences";

/**
 * Labels of every account that has them, with create, rename and delete, and which of them the
 * sidebar shows as folders. Hidden labels stay in the account and in search; this is where they
 * are found again.
 */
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
  const queryClient = useQueryClient();
  const { stored } = useUiPreferences();
  const choices = useMemo(
    () => visibilityChoices(stored.values.labelVisibility ?? [], account.id),
    [stored.values.labelVisibility, account.id],
  );
  const all = mailboxes.data;
  const shown = useMemo(
    () => [...systemFolders(all ?? [], choices), ...pickerLabels(all ?? [], choices)],
    [all, choices],
  );
  const hidden = useMemo(() => hiddenLabels(all ?? [], choices), [all, choices]);
  const heading = useRef<HTMLHeadingElement>(null);
  const [deleting, setDeleting] = useState<Mailbox_Serialize | null>(null);

  // A choice equal to the default rule is not stored, so the list stays small.
  const choose = (mailbox: Mailbox_Serialize, show: boolean) => ({
    mailboxId: mailbox.id,
    shown: show === isShownByDefault(mailbox) ? null : show,
  });
  const showAllHidden = () => {
    heading.current?.focus();
    setLabelVisibility(
      queryClient,
      account.id,
      hidden.map((mailbox) => choose(mailbox, true)),
    );
  };
  const renderRow = (label: Mailbox_Serialize, show: boolean) => (
    <LabelRow
      key={label.id}
      accountId={account.id}
      label={label}
      shown={show}
      onToggleShown={() => {
        // The row moves between lists and may enter closed Hidden details. Keep
        // focus on the account heading, which survives either optimistic update.
        heading.current?.focus();
        setLabelVisibility(queryClient, account.id, [choose(label, !show)]);
      }}
      onDelete={() => setDeleting(label)}
    />
  );

  return (
    <section aria-label={`Labels of ${account.label}`}>
      <div className="group-heading">
        <h3 ref={heading} tabIndex={-1}>
          {account.label}
        </h3>
      </div>
      {mailboxes.isPending && <p role="status">Loading labels…</p>}
      {mailboxes.isError && <p role="alert">{describeError(mailboxes.error)}</p>}
      {mailboxes.isSuccess && shown.length === 0 && hidden.length === 0 && <p>No labels yet.</p>}
      {shown.length > 0 && (
        <>
          <h4 className="label-subheading">Folders</h4>
          <p className="label-hint">
            Labels the sidebar shows. A label named with slashes, like Clients/Acme, is nested.
          </p>
          <ul className="label-manager">{shown.map((label) => renderRow(label, true))}</ul>
        </>
      )}
      {hidden.length > 0 && (
        <details className="label-hidden">
          <summary>Hidden ({hidden.length})</summary>
          <p className="label-hint">
            Not in the sidebar or the label picker, but still in your account and in the command
            palette. Names in square brackets, like those made by Superhuman, start here.
          </p>
          <ul className="label-manager">{hidden.map((label) => renderRow(label, false))}</ul>
          <Button variant="outline" size="sm" onClick={showAllHidden}>
            Show all hidden
          </Button>
        </details>
      )}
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
  /** Whether the sidebar shows it. */
  shown: boolean;
  onToggleShown: () => void;
  onDelete: () => void;
};

function LabelRow({ accountId, label, shown, onToggleShown, onDelete }: LabelRowProps) {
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

  const visibilityButton = (
    <Button
      variant="ghost"
      size="sm"
      aria-label={`${shown ? "Hide" : "Show"} ${systemFolderTitle(label)}`}
      onClick={onToggleShown}
    >
      {shown ? "Hide" : "Show"}
    </Button>
  );
  // The provider's own labels (inbox categories, importance, chat) can be shown or hidden but
  // not renamed or deleted.
  if (!isOwnLabel(label)) {
    return (
      <li>
        <span className="label-name">{systemFolderTitle(label)}</span>
        <div className="account-card-actions">{visibilityButton}</div>
      </li>
    );
  }

  if (editedName === null) {
    return (
      <li>
        <span className="label-name">{label.name}</span>
        <div className="account-card-actions">
          {visibilityButton}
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
