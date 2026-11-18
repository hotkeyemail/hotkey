import { Button } from "@hotkey/ui";
import { AddIcon as Plus, ShieldCheckIcon as ShieldCheck } from "@hotkey/ui/icons";
import { useAccounts } from "../../lib/mail";
import { useUiPreferences } from "../ui-preferences";

export function AccountsSettings() {
  const app = useUiPreferences();
  const { accounts } = useAccounts();
  return (
    <>
      <div className="settings-group">
        <div className="group-heading">
          <h3>Your accounts</h3>
          <Button variant="outline" size="sm" onClick={() => app.setOverlay("connect")}>
            <Plus />
            Add account
          </Button>
        </div>
        {accounts.map((account, index) => (
          <div className="account-card" key={account.id}>
            <span className="large-monogram">{index === 0 ? "P" : "W"}</span>
            <div>
              <strong>{account.label}</strong>
              <p>{index === 0 ? "you" : "work"}@example.test</p>
              <small>Synthetic fixture · no connection</small>
            </div>
            <span className="demo-pill">Demo</span>
          </div>
        ))}
      </div>
      <div className="settings-callout">
        <ShieldCheck />
        <div>
          <h3>Direct by design.</h3>
          <p>
            Hotkey is designed to connect directly to your providers. No Hotkey account or hosted
            application backend is required.
          </p>
        </div>
      </div>
      <p className="fine-print">
        Gmail is planned first. IMAP / SMTP and Outlook follow. Adding a real account is not
        available yet.
      </p>
    </>
  );
}
