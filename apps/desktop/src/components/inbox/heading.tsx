import type { AccountScope } from "../../lib/account-scope";
import type { Account } from "../../lib/tauri/generated/bindings";
import { AccountSelector } from "../sidebar/account-selector";

type MailboxHeadingProps = {
  title: string;
  count: string | number;
  accounts: Account[];
  scope: AccountScope;
  /** How many conversations are selected while select mode is on. */
  selecting?: number;
};

/**
 * A compact account / mailbox breadcrumb when the sidebar is closed. The mailbox title
 * stays next to the account selector, and the count stays at the trailing edge.
 */
export function MailboxHeading({ title, count, accounts, scope, selecting }: MailboxHeadingProps) {
  const showCrumb = accounts.length > 1;
  return (
    <div className="mailbox-heading-main">
      {showCrumb && (
        <span className="mailbox-crumb">
          <AccountSelector accounts={accounts} scope={scope} variant="crumb" />
          <span className="mailbox-crumb-slash" aria-hidden="true">
            /
          </span>
        </span>
      )}
      <h1 className="mailbox-title">{title}</h1>
      {selecting !== undefined && (
        <span className="mailbox-selecting" role="status">
          Selecting · {selecting}
          <span className="sr-only"> selected</span>
        </span>
      )}
      <span className="mailbox-count">{count}</span>
    </div>
  );
}
