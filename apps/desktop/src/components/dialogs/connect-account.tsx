import { Button, Dialog } from "@hotkey/ui";
import { useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { useState } from "react";
import { setAccountScope } from "../../lib/account-scope";
import { describeError } from "../../lib/error";
import { accountsQuery, cancelConnectAccount } from "../../lib/mail";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { useConnectAccount } from "../accounts/hooks/use-connect-account";
import { AccountIdentityDialog } from "../accounts/identity-dialog";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";

export function ConnectAccount() {
  const { setOverlay } = useUiPreferences();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const connect = useConnectAccount();
  const { accounts } = useAccounts();
  // The account just connected, until the person has chosen how it looks.
  const [naming, setNaming] = useState<number | null>(null);

  function signIn() {
    const known = new Set(queryClient.getQueryData(accountsQuery.queryKey)?.map((a) => a.id));
    connect.mutate(null, {
      onSuccess: (accountId) => {
        if (known.has(accountId)) {
          // Signing in again as an account that was already connected only refreshes it.
          finish(accountId);
          return;
        }
        setNaming(accountId);
      },
    });
  }

  function finish(accountId: number) {
    setOverlay(null);
    void navigate({ to: "/", search: { account: accountId } });
  }

  function close() {
    if (connect.isPending) {
      void cancelConnectAccount();
    }
    setOverlay(null);
  }

  const named = accounts.find((account) => account.id === naming);
  if (naming !== null && named) {
    return (
      <AccountIdentityDialog
        account={named}
        onClose={() => {
          // Showing the new account's mail is the natural next step; the scope follows.
          setAccountScope(queryClient, named.id);
          finish(named.id);
        }}
      />
    );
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
