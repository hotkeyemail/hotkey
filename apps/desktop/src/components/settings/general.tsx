import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@hotkey/ui";
import {
  InfoIcon as Info,
  MonitorIcon as Monitor,
  RefreshCwIcon as RefreshCw,
  SentIcon as Sent,
} from "@hotkey/ui/icons";
import { getRouteApi } from "@tanstack/react-router";
import {
  draftDelayPresets,
  pollIntervalPresets,
  recheckIntervalPresets,
  secondsOptions,
  undoWindowPresets,
} from "../../lib/preferences";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { useViewedAccount } from "../accounts/hooks/use-viewed-account";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { DesktopIntegrationSettings } from "./desktop-integration";
import { SecondsSelect } from "./seconds-select";
import { UpdateSettings } from "./updates";

const Route = getRouteApi("/_app/settings");

export function GeneralSettings() {
  const app = useUiPreferences();
  const { values, limits } = app.stored;
  const { accounts } = useAccounts();
  const accountId = useViewedAccount().accountId ?? null;
  const navigate = Route.useNavigate();
  return (
    <>
      <div className="settings-group">
        <h3>
          <Monitor size={14} aria-hidden="true" />
          Workspace
        </h3>
        <div className="setting-row">
          <div>
            <strong>Viewed account</strong>
            <p>Choose the account shown in this settings view.</p>
          </div>
          <Select
            items={accounts.map((account) => ({
              value: account.id,
              label: account.label,
            }))}
            value={accountId}
            onValueChange={(value) => {
              if (value !== null) {
                void navigate({
                  // The mailbox and folder belong to the account shown until now.
                  search: (previous) => ({
                    ...previous,
                    account: value,
                    mailbox: undefined,
                    folder: undefined,
                  }),
                });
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
        <h3>
          <Sent size={14} aria-hidden="true" />
          Sending
        </h3>
        <div className="setting-row">
          <div>
            <strong>Undo send</strong>
            <p>Delay delivery to give yourself time to undo.</p>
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
        <h3>
          <RefreshCw size={14} aria-hidden="true" />
          Sync
        </h3>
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
            <p>Check Sent for messages with an unknown delivery status.</p>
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
            <p>Upload drafts after you stop typing.</p>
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
