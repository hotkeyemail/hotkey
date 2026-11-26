import { Button } from "@hotkey/ui";
import { LockIcon, MailIcon, RefreshCwIcon, ShieldCheckIcon } from "@hotkey/ui/icons";
import { type CSSProperties, useEffect, useId, useRef } from "react";
import { accountColorValue, MAX_ACCOUNT_NAME_CHARS } from "../../lib/account-profile";
import { describeError } from "../../lib/error";
import type { Account } from "../../lib/tauri/generated/bindings";
import { useAccountIdentity } from "../accounts/hooks/use-account-identity";
import { AccountIconPicker } from "../accounts/icon-picker";
import { StepFrame } from "./step-frame";

/** The step after signing in: a profile card to edit the new account's name, icon and color. */
export function NameAccountStep({ account, onDone }: { account: Account; onDone: () => void }) {
  const identity = useAccountIdentity(account, onDone);
  const formId = useId();
  const nameId = useId();
  const nameInput = useRef<HTMLInputElement>(null);
  const { appearance, setAppearance, valid, problem, save } = identity;

  // Typing starts at once, replacing the suggested name.
  useEffect(() => {
    nameInput.current?.select();
  }, []);

  return (
    <StepFrame
      step="account"
      title="Customize your account"
      description="Give it a name, an icon and a color so you can tell your accounts apart at a glance."
      onBack={null}
      primaryAction={
        <Button
          type="submit"
          form={formId}
          className="onboarding-primary"
          disabled={!valid || save.isPending}
        >
          Continue<kbd>↵</kbd>
        </Button>
      }
    >
      <form
        id={formId}
        className="name-account"
        onSubmit={(event) => {
          event.preventDefault();
          identity.submit();
        }}
      >
        <div
          className="profile-card"
          style={{ "--account-color": accountColorValue(appearance.color) } as CSSProperties}
        >
          <div className="profile-card-head">
            <AccountIconPicker
              appearance={appearance}
              providerLabel={account.providerLabel}
              label="Change icon and color"
              disabled={save.isPending}
              onChange={(change) => setAppearance({ ...appearance, ...change })}
            />
            <div className="profile-card-text">
              <label htmlFor={nameId} className="sr-only">
                Name
              </label>
              <input
                ref={nameInput}
                id={nameId}
                className="profile-card-name"
                disabled={save.isPending}
                value={appearance.name}
                maxLength={MAX_ACCOUNT_NAME_CHARS}
                aria-invalid={!valid}
                aria-describedby={problem ? `${nameId}-problem` : undefined}
                placeholder="Account name"
                onChange={(event) => setAppearance({ ...appearance, name: event.target.value })}
              />
              {problem && (
                <p id={`${nameId}-problem`} className="field-problem" aria-live="polite">
                  {problem}
                </p>
              )}
              <p className="profile-card-email">{account.label}</p>
            </div>
          </div>
          <dl className="profile-card-facts">
            <div>
              <dt>
                <MailIcon size={14} />
                Provider
              </dt>
              <dd>{account.providerLabel}</dd>
            </div>
            <div>
              <dt>
                <ShieldCheckIcon size={14} />
                Access
              </dt>
              <dd>
                {[
                  account.canReadInbox && "Read",
                  account.canOrganize && "Organize",
                  account.supportsStars && "Stars",
                ]
                  .filter(Boolean)
                  .join(" · ") || "Limited"}
              </dd>
            </div>
            <div>
              <dt>
                <LockIcon size={14} />
                Sign-in
              </dt>
              <dd>System credential store</dd>
            </div>
            <div>
              <dt>
                <RefreshCwIcon size={14} />
                Mail
              </dt>
              <dd>Downloading to this device</dd>
            </div>
          </dl>
        </div>
        {save.isError && <p role="alert">{describeError(save.error)}</p>}
      </form>
    </StepFrame>
  );
}
