import { Button } from "@hotkey/ui";
import { useEffect, useId, useRef } from "react";
import { MAX_ACCOUNT_NAME_CHARS } from "../../lib/account-profile";
import { describeError } from "../../lib/error";
import type { Account } from "../../lib/tauri/generated/bindings";
import { AccountIconPicker } from "../accounts/icon-picker";
import { useAccountIdentity } from "../accounts/identity-fields";
import { StepFrame } from "./step-frame";

/** The step after signing in: a profile card to edit the new account's name, icon and color. */
export function NameAccountStep({ account, onDone }: { account: Account; onDone: () => void }) {
  const identity = useAccountIdentity(account, onDone);
  const formId = useId();
  const nameId = useId();
  const nameInput = useRef<HTMLInputElement>(null);
  const { appearance, setAppearance, valid, save } = identity;

  // Typing starts at once, replacing the suggested name.
  useEffect(() => {
    nameInput.current?.select();
  }, []);

  return (
    <StepFrame
      step="account"
      title="Name your account"
      description={`Choose how ${account.label} appears in Hotkey.`}
      onBack={null}
      primaryAction={
        <Button
          type="submit"
          form={formId}
          className="onboarding-primary"
          disabled={!valid || save.isPending}
        >
          Continue<kbd>↵</kbd>
        </Button>
      }
    >
      <form
        id={formId}
        className="name-account"
        onSubmit={(event) => {
          event.preventDefault();
          identity.submit();
        }}
      >
        <div className="profile-card">
          <AccountIconPicker
            appearance={appearance}
            providerLabel={account.providerLabel}
            label="Change icon and color"
            disabled={save.isPending}
            onChange={(change) => setAppearance({ ...appearance, ...change })}
          />
          <div className="profile-card-text">
            <label htmlFor={nameId} className="sr-only">
              Name
            </label>
            <input
              ref={nameInput}
              id={nameId}
              className="profile-card-name"
              disabled={save.isPending}
              value={appearance.name}
              maxLength={MAX_ACCOUNT_NAME_CHARS}
              aria-invalid={!valid}
              placeholder="Account name"
              onChange={(event) => setAppearance({ ...appearance, name: event.target.value })}
            />
            <p className="profile-card-email">{account.label}</p>
            <p className="profile-card-provider">{account.providerLabel}</p>
          </div>
        </div>
        {save.isError && <p role="alert">{describeError(save.error)}</p>}
      </form>
    </StepFrame>
  );
}
