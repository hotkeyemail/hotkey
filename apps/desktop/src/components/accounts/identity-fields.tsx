import { Input } from "@hotkey/ui";
import { useId, useState } from "react";
import {
  isValidAccountName,
  MAX_ACCOUNT_NAME_CHARS,
  useSetAccountAppearance,
} from "../../lib/account-profile";
import { describeError } from "../../lib/error";
import type { Account, AccountAppearance } from "../../lib/tauri/generated/bindings";
import { AccountIconPicker } from "./icon-picker";

/**
 * The state of naming a new account and picking its icon and color, starting from the defaults it
 * already has. `submit` saves a change, or just finishes when nothing changed.
 */
export function useAccountIdentity(account: Account, onDone: () => void) {
  const save = useSetAccountAppearance();
  const [appearance, setAppearance] = useState<AccountAppearance>(account.appearance);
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
      onDone();
      return;
    }
    save.mutate(
      { accountId: account.id, appearance: { ...appearance, name: appearance.name.trim() } },
      { onSuccess: onDone },
    );
  }

  return { appearance, setAppearance, valid, save, submit };
}

type AccountIdentityFieldsProps = {
  account: Account;
  identity: ReturnType<typeof useAccountIdentity>;
  portalContainer?: React.ComponentProps<typeof AccountIconPicker>["portalContainer"];
};

/** The name field with the icon and color picker beside it, and any save error below. */
export function AccountIdentityFields({
  account,
  identity,
  portalContainer,
}: AccountIdentityFieldsProps) {
  const nameId = useId();
  const { appearance, setAppearance, valid, save } = identity;
  return (
    <>
      <label htmlFor={nameId}>Name</label>
      <div className="identity-name-row">
        <AccountIconPicker
          appearance={appearance}
          providerLabel={account.providerLabel}
          label="Change icon and color"
          disabled={save.isPending}
          portalContainer={portalContainer}
          onChange={(change) => setAppearance({ ...appearance, ...change })}
        />
        <Input
          id={nameId}
          disabled={save.isPending}
          value={appearance.name}
          maxLength={MAX_ACCOUNT_NAME_CHARS}
          aria-invalid={!valid}
          onChange={(event) => setAppearance({ ...appearance, name: event.target.value })}
        />
      </div>
      {save.isError && <p role="alert">{describeError(save.error)}</p>}
    </>
  );
}
