import { Button } from "@hotkey/ui";
import { useEffect, useId, useRef } from "react";
import type { Account } from "../../lib/tauri/generated/bindings";
import { AccountMark } from "../account-mark";
import { AccountIdentityFields, useAccountIdentity } from "../accounts/identity-fields";
import { StepFrame } from "./step-frame";

/** Names people commonly give an account; one click fills the field. */
const SUGGESTIONS = ["Personal", "Work", "School", "Side project"];

/** The step after signing in: the new account's name, icon and color, on the page itself. */
export function NameAccountStep({ account, onDone }: { account: Account; onDone: () => void }) {
  const identity = useAccountIdentity(account, onDone);
  const formId = useId();
  const form = useRef<HTMLFormElement>(null);
  const { appearance, setAppearance } = identity;
  const name = appearance.name.trim();

  // Typing starts at once, replacing the suggested name.
  useEffect(() => {
    form.current?.querySelector("input")?.select();
  }, []);

  function suggest(suggestion: string) {
    setAppearance({ ...appearance, name: suggestion });
    form.current?.querySelector("input")?.focus();
  }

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
          disabled={!identity.valid || identity.save.isPending}
        >
          Continue<kbd>↵</kbd>
        </Button>
      }
    >
      <form
        ref={form}
        id={formId}
        className="identity-form name-account"
        onSubmit={(event) => {
          event.preventDefault();
          identity.submit();
        }}
      >
        <div className="name-account-preview" aria-hidden="true">
          <AccountMark appearance={appearance} providerLabel={account.providerLabel} size={18} />
          <span className="name-account-preview-name">{name || "Account name"}</span>
          <span className="name-account-preview-email">{account.label}</span>
        </div>
        <div className="name-account-fields">
          <AccountIdentityFields account={account} identity={identity} />
        </div>
        <fieldset className="name-account-suggestions">
          <legend className="sr-only">Suggested names</legend>
          {SUGGESTIONS.map((suggestion) => (
            <button
              key={suggestion}
              type="button"
              className="name-account-chip"
              aria-pressed={name === suggestion}
              disabled={identity.save.isPending}
              onClick={() => suggest(suggestion)}
            >
              {suggestion}
            </button>
          ))}
        </fieldset>
        <p className="name-account-hint">
          Click the icon to change its look. You can edit all of this later in Settings.
        </p>
      </form>
    </StepFrame>
  );
}
