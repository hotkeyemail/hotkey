import { Button, Dialog } from "@hotkey/ui";
import { useNavigate } from "@tanstack/react-router";
import { describeError } from "../../lib/error";
import { cancelConnectAccount, useConnectAccount } from "../../lib/mail";
import { useUiPreferences } from "../ui-preferences";

export function ConnectAccount() {
  const { setOverlay } = useUiPreferences();
  const navigate = useNavigate();
  const connect = useConnectAccount();

  function signIn() {
    connect.mutate(null, {
      onSuccess: (account) => {
        setOverlay(null);
        void navigate({ to: "/", search: { account } });
      },
    });
  }

  function close() {
    if (connect.isPending) {
      void cancelConnectAccount();
    }
    setOverlay(null);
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
