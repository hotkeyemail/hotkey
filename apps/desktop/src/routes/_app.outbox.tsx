import { createFileRoute } from "@tanstack/react-router";
import { useAccounts } from "../components/accounts/hooks/use-accounts";
import { Outbox } from "../components/outbox";
import { accountsQuery } from "../lib/mail";

export const Route = createFileRoute("/_app/outbox")({
  loader: ({ context: { queryClient } }) => queryClient.ensureQueryData(accountsQuery),
  component: OutboxRoute,
});

function OutboxRoute() {
  const { account } = Route.useSearch();
  const { accounts } = useAccounts();
  return <Outbox accounts={accounts.filter(({ id }) => account === undefined || id === account)} />;
}
