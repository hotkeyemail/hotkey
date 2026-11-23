import { Button } from "@hotkey/ui";
import { useId } from "react";
import type { Account } from "../../lib/tauri/generated/bindings";
import { AccountIdentityFields, useAccountIdentity } from "../accounts/identity-fields";
import { StepFrame } from "./step-frame";

/** The step after signing in: the new account's name, icon and color, on the page itself. */
export function NameAccountStep({ account, onDone }: { account: Account; onDone: () => void }) {
  const identity = useAccountIdentity(account, onDone);
  const formId = useId();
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
        id={formId}
        className="identity-form"
        onSubmit={(event) => {
          event.preventDefault();
          identity.submit();
        }}
      >
        <AccountIdentityFields account={account} identity={identity} />
      </form>
    </StepFrame>
  );
}
