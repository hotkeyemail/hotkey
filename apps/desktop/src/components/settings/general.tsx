import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@hotkey/ui";
import { InfoIcon as Info } from "@hotkey/ui/icons";
import { getRouteApi } from "@tanstack/react-router";
import { useAccounts } from "../../lib/mail";
import {
  draftDelayPresets,
  pollIntervalPresets,
  recheckIntervalPresets,
  secondsOptions,
  undoWindowPresets,
} from "../../lib/preferences";
import { useUiPreferences } from "../ui-preferences";
import { UpdateSettings } from "../updates";
import { DesktopIntegrationSettings } from "./desktop-integration";
import { SecondsSelect } from "./seconds-select";

const AppRoute = getRouteApi("/_app");
const Route = getRouteApi("/_app/settings");

export function GeneralSettings() {
  const app = useUiPreferences();
  const { values, limits } = app.stored;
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
            <p>
              The account whose mail the window shows. Hotkey remembers it for your next launch.
            </p>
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
      </div>
      <DesktopIntegrationSettings />
      <UpdateSettings />
      <div className="settings-group">
        <h3>Sending</h3>
        <div className="setting-row">
          <div>
            <strong>Undo send</strong>
            <p>
              How long a sent message waits before it leaves, so you can take it back. Applies to
              the next message you send.
            </p>
          </div>
          <SecondsSelect
            label="Undo send window"
            options={secondsOptions(undoWindowPresets, limits.undoWindow, values.undoWindowSeconds)}
            value={values.undoWindowSeconds}
            onChange={(undoWindowSeconds) => app.update({ undoWindowSeconds })}
          />
        </div>
      </div>
      <div className="settings-group">
        <h3>Sync</h3>
        <div className="setting-row">
          <div>
            <strong>Check for new mail</strong>
            <p>How often Hotkey asks your provider for changes.</p>
          </div>
          <SecondsSelect
            label="Check for new mail every"
            options={secondsOptions(
              pollIntervalPresets,
              limits.pollInterval,
              values.pollIntervalSeconds,
            )}
            value={values.pollIntervalSeconds}
            onChange={(pollIntervalSeconds) => app.update({ pollIntervalSeconds })}
          />
        </div>
        <div className="setting-row">
          <div>
            <strong>Re-check uncertain sends</strong>
            <p>How often a message with an unknown outcome is looked for in sent mail.</p>
          </div>
          <SecondsSelect
            label="Re-check uncertain sends every"
            options={secondsOptions(
              recheckIntervalPresets,
              limits.uncertainRecheckInterval,
              values.uncertainRecheckSeconds,
            )}
            value={values.uncertainRecheckSeconds}
            onChange={(uncertainRecheckSeconds) => app.update({ uncertainRecheckSeconds })}
          />
        </div>
        <div className="setting-row">
          <div>
            <strong>Upload drafts</strong>
            <p>
              How long a draft is left alone after an edit before it is uploaded to your provider.
            </p>
          </div>
          <SecondsSelect
            label="Upload drafts after"
            options={secondsOptions(
              draftDelayPresets,
              limits.draftPushDelay,
              values.draftPushDelaySeconds,
            )}
            value={values.draftPushDelaySeconds}
            onChange={(draftPushDelaySeconds) => app.update({ draftPushDelaySeconds })}
          />
        </div>
      </div>
      <div className="settings-footnote">
        <Info size={14} />
        Preferences are saved on this device. Sync intervals apply to running workers.
      </div>
    </>
  );
}
