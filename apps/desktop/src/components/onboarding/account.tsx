import { Button, Spinner } from "@hotkey/ui";
import {
  CheckIcon as Check,
  ChevronRightIcon as ChevronRight,
  GoogleIcon,
  MailIcon,
  MicrosoftIcon,
  ShieldCheckIcon as ShieldCheck,
} from "@hotkey/ui/icons";
import { useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { type RefObject, useEffect, useReducer, useRef, useState } from "react";
import { describeError } from "../../lib/error";
import { accountsQuery, cancelConnectAccount } from "../../lib/mail";
import {
  findSignInProvider,
  initialSignInState,
  isCurrentAttempt,
  nextStep,
  type SignInProvider,
  type SignInProviderId,
  type SignInState,
  signInProviders,
  signInReducer,
} from "../../lib/onboarding";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { useConnectAccount } from "../accounts/hooks/use-connect-account";
import { useAutofocus } from "./hooks/use-autofocus";
import { NameAccountStep } from "./name-account";
import { StepFrame } from "./step-frame";

const accountNextStep = nextStep("account");

/**
 * Connects an account through Rust's sign-in. Rust opens the browser, stores the
 * credentials in the OS credential store and resolves only once the account is saved; this
 * step shows that progress and its typed outcome.
 */
export function AccountStep() {
  const [state, dispatch] = useReducer(signInReducer, initialSignInState);
  const connectAccount = useConnectAccount();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const { accounts } = useAccounts();
  // The account just connected, until the person has chosen how it looks.
  const [naming, setNaming] = useState<number | null>(null);
  // The latest state, so a sign-in that resolves late can tell whether it still counts.
  const latestState = useRef(state);
  latestState.current = state;

  const selectProvider = (provider: SignInProviderId) => {
    // The reducer decides whether this starts a sign-in and numbers the attempt;
    // computing it here too lets the command's outcome name the same attempt.
    const started = signInReducer(state, { type: "select", provider });
    if (started.phase !== "signing-in") {
      return;
    }
    dispatch({ type: "select", provider });
    const { attempt } = started;
    const known = new Set(queryClient.getQueryData(accountsQuery.queryKey)?.map((a) => a.id));
    connectAccount.mutateAsync(null).then(
      (accountId) => {
        // Only the attempt still on screen connects and is named; any other result is ignored.
        const current = isCurrentAttempt(latestState.current, attempt);
        dispatch({ type: "succeeded", attempt });
        if (current && !known.has(accountId)) {
          setNaming(accountId);
        }
      },
      (error: unknown) => dispatch({ type: "failed", attempt, message: describeError(error) }),
    );
  };

  const cancel = () => {
    if (state.phase === "signing-in") {
      void cancelConnectAccount();
    }
    dispatch({ type: "cancel" });
  };

  const continueToNextStep = () => {
    if (accountNextStep) {
      void navigate({ to: accountNextStep.path });
    }
  };
  const retry = state.phase === "failed" ? () => selectProvider(state.provider) : undefined;

  useChooserKeys(state, selectProvider);

  const { onBack, backLabel } = backBehaviorFor(state, cancel);
  const namingAccount = accounts.find((account) => account.id === naming);

  if (namingAccount) {
    return <NameAccountStep account={namingAccount} onDone={() => setNaming(null)} />;
  }

  return (
    <StepFrame
      step="account"
      title="Connect your mail"
      description="Hotkey talks to your provider directly. There is no Hotkey account, and credentials stay in your system's credential store."
      onBack={onBack}
      backLabel={backLabel}
      onContinue={state.phase === "connected" ? continueToNextStep : retry}
      primaryAction={primaryActionFor(state, continueToNextStep, retry)}
    >
      {state.phase === "choosing" && <ProviderList onSelect={selectProvider} />}
      {state.phase === "signing-in" && (
        <SignInProgress provider={findSignInProvider(state.provider)} />
      )}
      {state.phase === "failed" && (
        <SignInFailure provider={findSignInProvider(state.provider)} message={state.message} />
      )}
      {state.phase === "connected" && (
        <ConnectedSummary provider={findSignInProvider(state.provider)} />
      )}
      <p className="onboarding-notice">
        <ShieldCheck size={14} />
        Hotkey asks Google for full Gmail access so it can read, organize and send your mail. Your
        sign-in is stored only in your system's credential store.
      </p>
    </StepFrame>
  );
}

/** Esc and the Back button step out of the current phase; a finished connection has nothing to undo. */
function backBehaviorFor(state: SignInState, cancel: () => void) {
  switch (state.phase) {
    case "choosing":
      // Leaves the account step for the previous one.
      return { onBack: undefined, backLabel: "Back" };
    case "signing-in":
      return { onBack: cancel, backLabel: "Cancel" };
    case "failed":
      return { onBack: cancel, backLabel: "Back" };
    case "connected":
      return { onBack: null, backLabel: "Back" };
  }
}

function primaryActionFor(
  state: SignInState,
  continueToNextStep: () => void,
  retry: (() => void) | undefined,
) {
  if (state.phase === "connected") {
    return (
      <Button className="onboarding-primary" onClick={continueToNextStep}>
        Continue<kbd>↵</kbd>
      </Button>
    );
  }
  if (state.phase === "failed" && retry) {
    return (
      <Button className="onboarding-primary" onClick={retry}>
        Try again<kbd>↵</kbd>
      </Button>
    );
  }
  return null;
}

const arrowKeySteps: Record<string, number> = { ArrowDown: 1, ArrowUp: -1 };

/** Up and Down move focus between the enabled buttons inside `list`, wrapping at either end. */
function useArrowKeyFocus(list: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const container = list.current;
    if (!container) {
      return;
    }
    const handleKeyDown = (event: KeyboardEvent) => {
      const step = arrowKeySteps[event.key];
      if (step === undefined) {
        return;
      }
      const buttons = [...container.querySelectorAll("button:not(:disabled)")];
      const focusedIndex = buttons.findIndex((button) => button.matches(":focus"));
      const nextIndex = (focusedIndex + step + buttons.length) % buttons.length;
      event.preventDefault();
      const nextButton = buttons[nextIndex];
      if (nextButton instanceof HTMLElement) {
        nextButton.focus();
      }
    };
    container.addEventListener("keydown", handleKeyDown);
    return () => container.removeEventListener("keydown", handleKeyDown);
  }, [list]);
}

function ProviderList({ onSelect }: { onSelect: (provider: SignInProviderId) => void }) {
  const firstProviderRef = useAutofocus<HTMLButtonElement>();
  const listRef = useRef<HTMLUListElement>(null);
  useArrowKeyFocus(listRef);
  return (
    <ul ref={listRef} className="onboarding-providers" aria-label="Email providers">
      {signInProviders.map((provider, index) => (
        <li key={provider.id}>
          <button
            type="button"
            ref={index === 0 ? firstProviderRef : undefined}
            className="onboarding-provider"
            disabled={!provider.available}
            onClick={() => onSelect(provider.id)}
          >
            <ProviderMark provider={provider} />
            <span className="onboarding-provider-text">
              <strong>{provider.name}</strong>
              <small>{provider.summary}</small>
            </span>
            {provider.available && <kbd>{index + 1}</kbd>}
            {provider.available && <ChevronRight size={14} aria-hidden="true" />}
          </button>
        </li>
      ))}
    </ul>
  );
}

/** The provider's own mark in the framed square the cards share. */
function ProviderMark({ provider }: { provider: SignInProvider }) {
  const Icon =
    provider.id === "gmail" ? GoogleIcon : provider.id === "outlook" ? MicrosoftIcon : MailIcon;
  return (
    <span className="onboarding-monogram" aria-hidden="true">
      <Icon size={18} />
    </span>
  );
}

function SignInProgress({ provider }: { provider: SignInProvider }) {
  return (
    <div className="onboarding-progress-panel" role="status" aria-live="polite">
      <h2>Connecting {provider.name}</h2>
      <ol>
        <li data-state="current">
          <span className="onboarding-progress-marker" aria-hidden="true">
            <Spinner size="sm" />
          </span>
          Approve access in the browser window that opened
        </li>
      </ol>
    </div>
  );
}

function SignInFailure({ provider, message }: { provider: SignInProvider; message: string }) {
  return (
    <div className="onboarding-connected" role="alert">
      <ProviderMark provider={provider} />
      <div>
        <h2>{provider.name} was not connected</h2>
        <p>{message}</p>
      </div>
    </div>
  );
}

function ConnectedSummary({ provider }: { provider: SignInProvider }) {
  return (
    <div className="onboarding-connected" role="status">
      <span className="onboarding-monogram connected" aria-hidden="true">
        <Check size={16} />
      </span>
      <div>
        <h2>{provider.name} connected</h2>
        <p>
          Your account is saved. Hotkey is downloading your mail to this device, so your inbox fills
          in as it arrives.
        </p>
      </div>
    </div>
  );
}

/** Number keys pick a provider while the list is showing. */
function useChooserKeys(state: SignInState, selectProvider: (provider: SignInProviderId) => void) {
  // The latest handler, so the listener below never calls one from an old render.
  const selectRef = useRef(selectProvider);
  selectRef.current = selectProvider;

  useEffect(() => {
    if (state.phase !== "choosing") {
      return;
    }
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) {
        return;
      }
      const provider = signInProviders[Number(event.key) - 1];
      if (provider?.available) {
        event.preventDefault();
        selectRef.current(provider.id);
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [state.phase]);
}
