import { Button, Input, Label, Spinner } from "@hotkey/ui";
import {
  CheckIcon as Check,
  ChevronRightIcon as ChevronRight,
  CircleIcon as Circle,
  ShieldCheckIcon as ShieldCheck,
} from "@hotkey/ui/icons";
import { useNavigate } from "@tanstack/react-router";
import {
  type Dispatch,
  type FormEvent,
  type RefObject,
  useEffect,
  useId,
  useReducer,
  useRef,
} from "react";
import {
  findSignInProvider,
  initialSignInState,
  nextStep,
  SIGN_IN_STEP_MS,
  type SignInEvent,
  type SignInProvider,
  type SignInProviderId,
  type SignInState,
  signInProviders,
  signInReducer,
} from "../../lib/onboarding";
import { StepFrame } from "./step-frame";
import { useAutofocus } from "./use-autofocus";

const accountNextStep = nextStep("account");
const IMAP_FORM_ID = "onboarding-imap-form";

/**
 * Mocked account connection. No provider is contacted and nothing typed here is
 * stored; the state machine only demonstrates the intended progress and recovery.
 */
export function AccountStep() {
  const [state, dispatch] = useReducer(signInReducer, initialSignInState);
  const navigate = useNavigate();

  const cancel = () => dispatch({ type: "cancel" });
  const continueToNextStep = () => {
    if (accountNextStep) {
      void navigate({ to: accountNextStep.path });
    }
  };

  useSignInTimer(state, dispatch);
  useChooserKeys(state, dispatch);

  const { onBack, backLabel } = backBehaviorFor(state, cancel);

  return (
    <StepFrame
      step="account"
      title="Connect your mail"
      description="Hotkey talks to your provider directly. There is no Hotkey account, and credentials stay in your Mac's Keychain."
      onBack={onBack}
      backLabel={backLabel}
      onContinue={state.phase === "connected" ? continueToNextStep : undefined}
      primaryAction={primaryActionFor(state, continueToNextStep)}
    >
      {state.phase === "choosing" && (
        <ProviderList onSelect={(provider) => dispatch({ type: "select", provider })} />
      )}
      {state.phase === "entering-details" && (
        <ImapDetailsForm onSubmit={() => dispatch({ type: "submit-details" })} />
      )}
      {state.phase === "signing-in" && (
        <SignInProgress
          provider={findSignInProvider(state.provider)}
          completedSteps={state.completedSteps}
        />
      )}
      {state.phase === "connected" && (
        <ConnectedSummary provider={findSignInProvider(state.provider)} />
      )}
      <p className="onboarding-notice">
        <ShieldCheck size={14} />
        Preview only. No real sign-in happens in this build, and nothing you enter is sent or
        stored.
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
    case "entering-details":
      return { onBack: cancel, backLabel: "Back" };
    case "signing-in":
      return { onBack: cancel, backLabel: "Cancel" };
    case "connected":
      return { onBack: null, backLabel: "Back" };
  }
}

function primaryActionFor(state: SignInState, continueToNextStep: () => void) {
  switch (state.phase) {
    case "entering-details":
      return (
        <Button type="submit" form={IMAP_FORM_ID} className="onboarding-primary">
          Connect<kbd>↵</kbd>
        </Button>
      );
    case "connected":
      return (
        <Button className="onboarding-primary" onClick={continueToNextStep}>
          Continue<kbd>↵</kbd>
        </Button>
      );
    default:
      return null;
  }
}

const arrowKeySteps: Record<string, number> = { ArrowDown: 1, ArrowUp: -1 };

/** Up and Down move focus between the buttons inside `list`, wrapping at either end. */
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
      const buttons = [...container.querySelectorAll("button")];
      const focusedIndex = buttons.findIndex((button) => button.matches(":focus"));
      const nextIndex = (focusedIndex + step + buttons.length) % buttons.length;
      event.preventDefault();
      buttons[nextIndex]?.focus();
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
            onClick={() => onSelect(provider.id)}
          >
            <span className="onboarding-monogram" aria-hidden="true">
              {provider.name[0]}
            </span>
            <span className="onboarding-provider-text">
              <strong>{provider.name}</strong>
              <small>{provider.summary}</small>
            </span>
            <kbd>{index + 1}</kbd>
            <ChevronRight size={14} aria-hidden="true" />
          </button>
        </li>
      ))}
    </ul>
  );
}

function ImapDetailsForm({ onSubmit }: { onSubmit: () => void }) {
  const emailId = useId();
  const passwordId = useId();
  const incomingId = useId();
  const outgoingId = useId();
  const emailRef = useAutofocus<HTMLInputElement>();

  const submit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    onSubmit();
  };

  return (
    <form id={IMAP_FORM_ID} className="onboarding-form" onSubmit={submit}>
      <div className="onboarding-field">
        <Label htmlFor={emailId}>Email address</Label>
        <Input
          id={emailId}
          ref={emailRef}
          type="email"
          required
          autoComplete="off"
          placeholder="you@example.com"
        />
      </div>
      <div className="onboarding-field">
        <Label htmlFor={passwordId}>Password or app password</Label>
        <Input id={passwordId} type="password" required autoComplete="off" />
      </div>
      <div className="onboarding-field-pair">
        <div className="onboarding-field">
          <Label htmlFor={incomingId}>Incoming server (IMAP)</Label>
          <Input id={incomingId} autoComplete="off" placeholder="Detected automatically" />
        </div>
        <div className="onboarding-field">
          <Label htmlFor={outgoingId}>Outgoing server (SMTP)</Label>
          <Input id={outgoingId} autoComplete="off" placeholder="Detected automatically" />
        </div>
      </div>
    </form>
  );
}

function lineState(index: number, completedSteps: number): "done" | "current" | "todo" {
  if (index < completedSteps) {
    return "done";
  }
  return index === completedSteps ? "current" : "todo";
}

function SignInProgress({
  provider,
  completedSteps,
}: {
  provider: SignInProvider;
  completedSteps: number;
}) {
  return (
    <div className="onboarding-progress-panel" role="status" aria-live="polite">
      <h2>Connecting {provider.name}</h2>
      <ol>
        {provider.steps.map((label, index) => {
          const isDone = index < completedSteps;
          const isCurrent = index === completedSteps;
          return (
            <li key={label} data-state={lineState(index, completedSteps)}>
              <span className="onboarding-progress-marker" aria-hidden="true">
                {isDone && <Check size={14} />}
                {isCurrent && <Spinner size="sm" />}
                {!isDone && !isCurrent && <Circle size={8} />}
              </span>
              {label}
            </li>
          );
        })}
      </ol>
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
        <p>Your mailbox is ready to sync. Next, make Hotkey feel like yours.</p>
      </div>
    </div>
  );
}

/** Advances the mocked sign-in one step per timer; cleanup makes late callbacks harmless. */
function useSignInTimer(state: SignInState, dispatch: Dispatch<SignInEvent>) {
  useEffect(() => {
    if (state.phase !== "signing-in") {
      return;
    }
    const timer = window.setTimeout(() => dispatch({ type: "step-finished" }), SIGN_IN_STEP_MS);
    return () => window.clearTimeout(timer);
  }, [state, dispatch]);
}

/** Number keys pick a provider while the list is showing. */
function useChooserKeys(state: SignInState, dispatch: Dispatch<SignInEvent>) {
  useEffect(() => {
    if (state.phase !== "choosing") {
      return;
    }
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) {
        return;
      }
      const provider = signInProviders[Number(event.key) - 1];
      if (provider) {
        event.preventDefault();
        dispatch({ type: "select", provider: provider.id });
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [state.phase, dispatch]);
}
