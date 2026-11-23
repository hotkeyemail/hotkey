import type { IconProps } from "@hotkey/ui/icons";
import type { ComponentType, CSSProperties } from "react";
import type { AccountScope } from "../../lib/account-scope";
import type { Account } from "../../lib/tauri/generated/bindings";
import { AccountSelector } from "../sidebar/account-selector";

/** The icon of the view on screen and the color it is drawn in, when it has one. */
export type TitleLook = { Icon: ComponentType<IconProps>; color: string | undefined };

type MailboxHeadingProps = {
  title: string;
  count: string | number;
  look: TitleLook | undefined;
  accounts: Account[];
  scope: AccountScope;
  /** Whether the list is of one account, so the heading can say which. */
  singleAccount: boolean;
};

/**
 * A compact account / mailbox breadcrumb when the sidebar is closed. The mailbox title
 * stays next to the account selector, and the count stays at the trailing edge.
 */
export function MailboxHeading({
  title,
  count,
  look,
  accounts,
  scope,
  singleAccount,
}: MailboxHeadingProps) {
  const showCrumb = singleAccount && accounts.length > 1 && scope.kind === "account";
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
      <h1 className="mailbox-title" style={{ "--title-color": look?.color } as CSSProperties}>
        {look && (
          <span className="mailbox-title-icon" aria-hidden="true">
            <look.Icon size={15} />
          </span>
        )}
        <span>{title}</span>
      </h1>
      <span className="mailbox-count">{count}</span>
    </div>
  );
}
