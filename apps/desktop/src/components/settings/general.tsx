import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue, Toggle } from "@hotkey/ui";
import { BellIcon as Bell, InfoIcon as Info, LaptopIcon as Laptop } from "@hotkey/ui/icons";
import { getRouteApi } from "@tanstack/react-router";
import { useAccounts } from "../../lib/mail";
import { useUiPreferences } from "../ui-preferences";

const AppRoute = getRouteApi("/_app");
const Route = getRouteApi("/_app/settings");

export function GeneralSettings() {
  const app = useUiPreferences();
  const { accounts } = useAccounts();
  const { account } = AppRoute.useSearch();
  const accountId = account ?? accounts[0]?.id ?? null;
  const navigate = Route.useNavigate();
  return (
    <>
      <div className="settings-group">
        <h3>Workspace</h3>
        <div className="setting-row">
          <div>
            <strong>Viewed account</strong>
            <p>Choose the account shown when you return to the inbox.</p>
          </div>
          <Select
            items={accounts.map((account) => ({
              value: account.id,
              label: account.label,
            }))}
            value={accountId}
            onValueChange={(value) => {
              if (value !== null) {
                void navigate({ search: (previous) => ({ ...previous, account: value }) });
              }
            }}
          >
            <SelectTrigger aria-label="Viewed account">
              <SelectValue placeholder="Choose account" />
            </SelectTrigger>
            <SelectContent>
              {accounts.map((account) => (
                <SelectItem key={account.id} value={account.id}>
                  {account.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
        <div className="setting-row">
          <div>
            <strong>Compact message list</strong>
            <p>A little more mail, a little less space.</p>
          </div>
          <Toggle checked={app.compact} onChange={app.setCompact} label="Compact message list" />
        </div>
        <div className="setting-row">
          <div>
            <strong>Interface animations</strong>
            <p>Subtle transitions. Always respects reduced motion.</p>
          </div>
          <Toggle checked={app.motion} onChange={app.setMotion} label="Interface animations" />
        </div>
      </div>
      <div className="settings-group">
        <h3>Coming into focus</h3>
        <div className="setting-row">
          <div>
            <strong>
              <Bell size={14} /> Notifications
            </strong>
            <p>Notification preferences arrive with real accounts.</p>
          </div>
          <span className="demo-pill">Not connected</span>
        </div>
        <div className="setting-row">
          <div>
            <strong>
              <Laptop size={14} /> Launch at login
            </strong>
            <p>System integration is not enabled in this build.</p>
          </div>
          <span className="demo-pill">Coming soon</span>
        </div>
      </div>
      <div className="settings-footnote">
        <Info size={14} />
        Preferences apply to this session and reset when you quit.
      </div>
    </>
  );
}
