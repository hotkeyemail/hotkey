import { Button, Dialog } from "@hotkey/ui";
import { useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { useState } from "react";
import { setAccountScope } from "../../lib/account-scope";
import { describeError } from "../../lib/error";
import { accountsQuery, cancelConnectAccount } from "../../lib/mail";
import type { Account } from "../../lib/tauri/generated/bindings";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { useConnectAccount } from "../accounts/hooks/use-connect-account";
import { AccountIdentityDialog } from "../accounts/identity-dialog";
import { useOverlays } from "./hooks/use-overlays";

export function ConnectAccount() {
  const overlays = useOverlays();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const connect = useConnectAccount();
  const { accounts } = useAccounts();
  const [naming, setNaming] = useState<number | null>(null);

  function signIn() {
    const known = new Set(queryClient.getQueryData(accountsQuery.queryKey)?.map((a) => a.id));
    connect.mutate(null, {
      onSuccess: (accountId) => {
        if (known.has(accountId)) {
          finish(accountId);
          return;
        }
        setNaming(accountId);
      },
    });
  }

  function finish(accountId: number) {
    overlays.close();
    void navigate({ to: "/", search: { account: accountId } });
  }

  function close() {
    if (connect.isPending) {
      void cancelConnectAccount();
    }
    overlays.close();
  }

  const named = accounts.find((account) => account.id === naming);
  if (naming !== null && named) {
    return <NameConnectedAccount account={named} />;
  }

  return (
    <Dialog open title="Connect an account" onClose={close}>
      <div className="connect-content">
        <p>Connect Gmail to download mail to this device.</p>
        {connect.isPending && <p role="status">Finish signing in with Google in your browser.</p>}
        {connect.isError && <p role="alert">{describeError(connect.error)}</p>}
        {connect.isPending ? (
          <Button variant="outline" onClick={close}>
            Cancel sign-in
          </Button>
        ) : (
          <Button onClick={signIn}>Sign in with Google</Button>
        )}
      </div>
    </Dialog>
  );
}

/** The last step for a new account: name it, then show its Inbox with the sidebar on it. */
export function NameConnectedAccount({ account }: { account: Account }) {
  const overlays = useOverlays();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  return (
    <AccountIdentityDialog
      account={account}
      onClose={() => {
        setAccountScope(queryClient, account.id);
        overlays.close();
        void navigate({ to: "/", search: { account: account.id } });
      }}
    />
  );
}
