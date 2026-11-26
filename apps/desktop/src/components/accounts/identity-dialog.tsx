import { Button, Dialog } from "@hotkey/ui";
import { useRef } from "react";
import type { Account } from "../../lib/tauri/generated/bindings";
import { useAccountIdentity } from "./hooks/use-account-identity";
import { AccountIdentityFields } from "./identity-fields";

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
  const identity = useAccountIdentity(account, onClose);
  const dialogRef = useRef<HTMLDialogElement>(null);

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
          identity.submit();
        }}
      >
        <header>
          <h2>Name your account</h2>
          <p>{account.label}</p>
        </header>
        <AccountIdentityFields account={account} identity={identity} portalContainer={dialogRef} />
        <div className="identity-actions">
          <Button type="submit" disabled={!identity.valid || identity.save.isPending}>
            Continue
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
