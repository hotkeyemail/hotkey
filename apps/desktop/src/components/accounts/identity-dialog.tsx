import { Button, Dialog } from "@hotkey/ui";
import { useId, useRef, useState } from "react";
import {
  isValidAccountName,
  MAX_ACCOUNT_NAME_CHARS,
  useSetAccountAppearance,
} from "../../lib/account-profile";
import { describeError } from "../../lib/error";
import type { Account, AccountAppearance } from "../../lib/tauri/generated/bindings";
import { AccountIconPicker } from "./icon-picker";

type IdentityDialogProps = {
  account: Account;
  onClose: () => void;
};

/**
 * Names a newly connected account and picks its icon and color, starting from the defaults it
 * already has. It cannot be dismissed without choosing: its defaults are saved, so Continue is
 * always one click away.
 */
export function AccountIdentityDialog({ account, onClose }: IdentityDialogProps) {
  const save = useSetAccountAppearance();
  const [appearance, setAppearance] = useState<AccountAppearance>(account.appearance);
  const nameId = useId();
  const dialogRef = useRef<HTMLDialogElement>(null);
  const valid = isValidAccountName(appearance.name);
  const unchanged =
    appearance.name.trim() === account.appearance.name &&
    appearance.color === account.appearance.color &&
    appearance.icon === account.appearance.icon;

  function submit() {
    if (!valid) {
      return;
    }
    if (unchanged) {
      onClose();
      return;
    }
    save.mutate(
      { accountId: account.id, appearance: { ...appearance, name: appearance.name.trim() } },
      { onSuccess: onClose },
    );
  }

  return (
    <Dialog
      dialogRef={dialogRef}
      open
      title="Name your account"
      hideHeader
      className="identity-dialog"
      onClose={() => undefined}
    >
      <form
        className="identity-form"
        onSubmit={(event) => {
          event.preventDefault();
          submit();
        }}
      >
        <header>
          <h2>Name your account</h2>
          <p>{account.label}</p>
        </header>
        <label htmlFor={nameId}>Name</label>
        <div className="identity-name-row">
          <AccountIconPicker
            appearance={appearance}
            providerLabel={account.providerLabel}
            label="Change icon and color"
            disabled={save.isPending}
            portalContainer={dialogRef}
            onChange={(change) => setAppearance({ ...appearance, ...change })}
          />
          <input
            id={nameId}
            disabled={save.isPending}
            value={appearance.name}
            maxLength={MAX_ACCOUNT_NAME_CHARS}
            aria-invalid={!valid}
            onChange={(event) => setAppearance({ ...appearance, name: event.target.value })}
          />
        </div>
        {save.isError && <p role="alert">{describeError(save.error)}</p>}
        <div className="identity-actions">
          <Button type="submit" disabled={!valid || save.isPending}>
            Continue
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
