import { Button, Dialog } from "@hotkey/ui";
import { useId, useState } from "react";
import {
  accountColorName,
  accountColors,
  accountColorValue,
  accountIconName,
  accountIcons,
  isValidAccountName,
  MAX_ACCOUNT_NAME_CHARS,
  useSetAccountAppearance,
} from "../../lib/account-profile";
import { describeError } from "../../lib/error";
import type { Account, AccountColor, AccountIcon } from "../../lib/tauri/generated/bindings";
import { AccountMark } from "../account-mark";

type IdentityDialogProps = {
  account: Account;
  /**
   * `new` follows a first connection: the account already has its defaults, the dialog cannot be
   * dismissed without choosing, and Continue keeps what is shown. `edit` can be cancelled.
   */
  mode: "new" | "edit";
  onClose: () => void;
};

/** Names an account and picks its color and icon, starting from what it has. */
export function AccountIdentityDialog({ account, mode, onClose }: IdentityDialogProps) {
  const save = useSetAccountAppearance();
  const [name, setName] = useState(account.appearance.name);
  const [color, setColor] = useState<AccountColor>(account.appearance.color);
  const [icon, setIcon] = useState<AccountIcon>(account.appearance.icon);
  const nameId = useId();
  const valid = isValidAccountName(name);
  const unchanged =
    name.trim() === account.appearance.name &&
    color === account.appearance.color &&
    icon === account.appearance.icon;

  function submit() {
    if (!valid) {
      return;
    }
    if (unchanged) {
      onClose();
      return;
    }
    save.mutate(
      { accountId: account.id, appearance: { name: name.trim(), color, icon } },
      { onSuccess: onClose },
    );
  }

  const preview = { name: name.trim() || account.appearance.name, color, icon };
  return (
    <Dialog
      open
      title={mode === "new" ? "Name your account" : "Edit account"}
      hideHeader
      className="identity-dialog"
      // A new account cannot be left unnamed by dismissing the dialog; its defaults are already
      // saved, so "Continue" is always one click away.
      onClose={mode === "edit" ? onClose : () => undefined}
    >
      <form
        className="identity-form"
        onSubmit={(event) => {
          event.preventDefault();
          submit();
        }}
      >
        <header>
          <h2>{mode === "new" ? "Name your account" : "Edit account"}</h2>
          <p>{account.label}</p>
        </header>
        <div className="identity-preview">
          <AccountMark appearance={preview} providerLabel={account.providerLabel} size={20} />
          <strong>{preview.name}</strong>
        </div>
        <label htmlFor={nameId}>Name</label>
        <input
          id={nameId}
          autoFocus
          value={name}
          maxLength={MAX_ACCOUNT_NAME_CHARS}
          aria-invalid={!valid}
          onChange={(event) => setName(event.target.value)}
        />
        <fieldset>
          <legend>Color</legend>
          <div className="identity-swatches">
            {accountColors.map((item) => (
              <label key={item} className="identity-option" title={accountColorName(item)}>
                <input
                  type="radio"
                  name="account-color"
                  value={item}
                  checked={color === item}
                  onChange={() => setColor(item)}
                  aria-label={accountColorName(item)}
                />
                <span className="identity-swatch" style={{ background: accountColorValue(item) }} />
              </label>
            ))}
          </div>
        </fieldset>
        <fieldset>
          <legend>Icon</legend>
          <div className="identity-icons">
            {accountIcons.map((item) => (
              <label key={item} className="identity-option" title={accountIconName(item)}>
                <input
                  type="radio"
                  name="account-icon"
                  value={item}
                  checked={icon === item}
                  onChange={() => setIcon(item)}
                  aria-label={accountIconName(item)}
                />
                <span className="identity-icon">
                  <AccountMark
                    appearance={{ ...preview, icon: item }}
                    providerLabel={account.providerLabel}
                  />
                </span>
              </label>
            ))}
          </div>
        </fieldset>
        {save.isError && <p role="alert">{describeError(save.error)}</p>}
        <div className="identity-actions">
          {mode === "edit" && (
            <Button type="button" variant="ghost" onClick={onClose}>
              Cancel
            </Button>
          )}
          <Button type="submit" disabled={!valid || save.isPending}>
            {mode === "new" ? "Continue" : "Save"}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
