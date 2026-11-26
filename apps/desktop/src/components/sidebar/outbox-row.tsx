import { SidebarMenuButton, SidebarMenuItem } from "@hotkey/ui";
import { SentIcon } from "@hotkey/ui/icons";
import { useQueries } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { pendingDeliveryQuery } from "../../lib/outgoing";

type OutboxRowProps = {
  accountIds: number[];
  accountId: number | undefined;
  active: boolean;
};

export function SidebarOutboxRow({ accountIds, accountId, active }: OutboxRowProps) {
  const queues = useQueries({
    queries: accountIds.map(pendingDeliveryQuery),
  });
  const count = queues.reduce((total, query) => total + (query.data?.length ?? 0), 0);
  const shown = count > 0 || queues.some((query) => query.isError);

  return (
    <SidebarMenuItem className="conditional-nav-row" data-shown={shown} inert={!shown}>
      <SidebarMenuButton
        render={<Link to="/outbox" search={{ account: accountId }} />}
        isActive={active}
      >
        <SentIcon />
        <span>Outbox</span>
        {count > 0 && (
          <span className="nav-count">
            <span aria-hidden="true">{count}</span>
            <span className="sr-only">{`, ${count} pending delivery`}</span>
          </span>
        )}
      </SidebarMenuButton>
    </SidebarMenuItem>
  );
}
