import { Input } from "@hotkey/ui";
import { useId } from "react";
import { MAX_ACCOUNT_NAME_CHARS } from "../../lib/account-profile";
import { describeError } from "../../lib/error";
import type { Account } from "../../lib/tauri/generated/bindings";
import type { useAccountIdentity } from "./hooks/use-account-identity";
import { AccountIconPicker } from "./icon-picker";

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
  const { appearance, setAppearance, valid, problem, save } = identity;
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
          aria-describedby={problem ? `${nameId}-problem` : undefined}
          onChange={(event) => setAppearance({ ...appearance, name: event.target.value })}
        />
      </div>
      {problem && (
        <p id={`${nameId}-problem`} className="field-problem" aria-live="polite">
          {problem}
        </p>
      )}
      {save.isError && <p role="alert">{describeError(save.error)}</p>}
    </>
  );
}
