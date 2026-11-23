import { Button, Dialog } from "@hotkey/ui";
import { ChevronLeftIcon, SearchIcon } from "@hotkey/ui/icons";
import { useId, useState } from "react";
import {
  accountColorName,
  accountColors,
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
  // The picker first lists icons; choosing one asks for its color, and choosing that applies both.
  const [picker, setPicker] = useState<"closed" | "icons" | "colors">("closed");
  const [pending, setPending] = useState<AccountIcon>(icon);
  const [filter, setFilter] = useState("");
  const nameId = useId();
  const valid = isValidAccountName(name);
  const unchanged =
    name.trim() === account.appearance.name &&
    color === account.appearance.color &&
    icon === account.appearance.icon;
  const shownIcons = accountIcons.filter((item) =>
    accountIconName(item).toLowerCase().includes(filter.trim().toLowerCase()),
  );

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

  function openPicker() {
    setPending(icon);
    setFilter("");
    setPicker(picker === "closed" ? "icons" : "closed");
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
        <label htmlFor={nameId}>Name</label>
        <div className="identity-name-row">
          <button
            type="button"
            className="identity-tile"
            aria-label="Change icon and color"
            aria-expanded={picker !== "closed"}
            onClick={openPicker}
          >
            <AccountMark appearance={preview} providerLabel={account.providerLabel} size={20} />
          </button>
          <input
            id={nameId}
            value={name}
            maxLength={MAX_ACCOUNT_NAME_CHARS}
            aria-invalid={!valid}
            onChange={(event) => setName(event.target.value)}
          />
        </div>
        {picker === "icons" && (
          <div className="identity-picker">
            <div className="identity-picker-search">
              <SearchIcon size={14} />
              <input
                autoFocus
                value={filter}
                placeholder="Filter…"
                aria-label="Filter icons"
                autoComplete="off"
                onChange={(event) => setFilter(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") {
                    event.preventDefault();
                    const first = shownIcons[0];
                    if (first) {
                      setPending(first);
                      setPicker("colors");
                    }
                  }
                }}
              />
            </div>
            <ul className="identity-grid" aria-label="Icons">
              {shownIcons.map((item) => (
                <li key={item}>
                  <button
                    type="button"
                    className="identity-cell"
                    aria-label={accountIconName(item)}
                    title={accountIconName(item)}
                    aria-pressed={icon === item}
                    onClick={() => {
                      setPending(item);
                      setPicker("colors");
                    }}
                  >
                    <AccountMark
                      appearance={{ ...preview, icon: item }}
                      providerLabel={account.providerLabel}
                    />
                  </button>
                </li>
              ))}
            </ul>
            {shownIcons.length === 0 && <p className="identity-none">No icon matches.</p>}
          </div>
        )}
        {picker === "colors" && (
          <div className="identity-picker">
            <div className="identity-picker-title">
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                aria-label="Back to icons"
                onClick={() => setPicker("icons")}
              >
                <ChevronLeftIcon />
              </Button>
              <span>Color for {accountIconName(pending)}</span>
            </div>
            <ul className="identity-grid" aria-label="Colors">
              {accountColors.map((item) => (
                <li key={item}>
                  <button
                    type="button"
                    className="identity-cell"
                    aria-label={accountColorName(item)}
                    title={accountColorName(item)}
                    aria-pressed={color === item && icon === pending}
                    onClick={() => {
                      setIcon(pending);
                      setColor(item);
                      setPicker("closed");
                    }}
                  >
                    <AccountMark
                      appearance={{ ...preview, icon: pending, color: item }}
                      providerLabel={account.providerLabel}
                      size={18}
                    />
                  </button>
                </li>
              ))}
            </ul>
          </div>
        )}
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
