import { useId } from "react";
import { useAccounts } from "../../lib/mail";
import { AccountMark } from "../account-mark";
import { MailChanges } from "./mail-changes";

/**
 * The changes each account has made to its provider, with undo for eligible ones and retry or
 * discard for failed work. They live here, apart from the account rows, which show only who the
 * account is and how it is doing.
 */
export function MailChangesSettings() {
  const { accounts } = useAccounts();
  const idBase = useId();
  if (accounts.length === 0) {
    return <p>No accounts connected.</p>;
  }
  return (
    <div className="settings-group">
      {accounts.map((account) => (
        <section key={account.id} className="mail-changes-account">
          <h3 className="mail-changes-heading">
            <AccountMark appearance={account.appearance} providerLabel={account.providerLabel} />
            {account.appearance.name}
          </h3>
          <MailChanges accountId={account.id} id={`${idBase}-${account.id}`} />
        </section>
      ))}
    </div>
  );
}
