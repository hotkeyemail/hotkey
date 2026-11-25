import {
  Button,
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandShortcut,
} from "@hotkey/ui";
import { ChevronLeftIcon } from "@hotkey/ui/icons";
import { useState } from "react";
import {
  accountColorName,
  accountColors,
  accountIconName,
  accountIcons,
  useSetAccountAppearance,
} from "../../lib/account-profile";
import { describeError } from "../../lib/error";
import type { Account, AccountColor, AccountIcon } from "../../lib/tauri/generated/bindings";
import { AccountMark } from "../account-mark";

type Step =
  | { kind: "account" }
  | { kind: "icon"; accountId: number }
  | { kind: "color"; accountId: number; icon: AccountIcon };

type AccountIconMenuProps = {
  accounts: readonly Account[];
  target: number | "choose";
  onBack: () => void;
  onSaved: () => void;
};

export function AccountIconMenu({ accounts, target, onBack, onSaved }: AccountIconMenuProps) {
  const [step, setStep] = useState<Step>(() =>
    target === "choose" ? { kind: "account" } : { kind: "icon", accountId: target },
  );
  const save = useSetAccountAppearance();
  const account =
    step.kind === "account"
      ? undefined
      : accounts.find((candidate) => candidate.id === step.accountId);

  function back() {
    if (save.isPending) {
      return;
    }
    save.reset();
    if (step.kind === "color") {
      setStep({ kind: "icon", accountId: step.accountId });
    } else if (step.kind === "icon" && target === "choose") {
      setStep({ kind: "account" });
    } else {
      onBack();
    }
  }

  function saveColor(account: Account, icon: AccountIcon, color: AccountColor) {
    if (save.isPending) {
      return;
    }
    if (account.appearance.icon === icon && account.appearance.color === color) {
      onSaved();
      return;
    }
    save.mutate(
      { accountId: account.id, appearance: { ...account.appearance, icon, color } },
      { onSuccess: onSaved },
    );
  }

  const label =
    step.kind === "account"
      ? "Choose an account"
      : step.kind === "icon"
        ? "Choose an icon"
        : "Choose a color";

  return (
    <Command
      key={step.kind}
      label={label}
      loop
      onKeyDown={(event) => {
        if (event.key === "Escape" && !event.nativeEvent.isComposing && event.keyCode !== 229) {
          event.preventDefault();
          back();
        }
      }}
    >
      <div className="palette-search">
        <Button
          variant="ghost"
          size="icon-sm"
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.stopPropagation();
            }
          }}
          onClick={back}
          disabled={save.isPending}
          aria-label="Back"
        >
          <ChevronLeftIcon />
        </Button>
        <CommandInput
          autoFocus
          className="h-16 text-base"
          aria-label={label}
          placeholder={label}
          readOnly={save.isPending}
        />
        <kbd>esc</kbd>
      </div>
      {save.isError && (
        <p className="palette-notice" role="alert">
          {describeError(save.error)}
        </p>
      )}
      {save.isPending && (
        <p className="palette-notice" role="status">
          Saving account icon…
        </p>
      )}
      <CommandList>
        <CommandEmpty>
          {step.kind === "account" || account ? "No matches." : "This account is unavailable."}
        </CommandEmpty>
        {step.kind === "account" &&
          accounts.map((candidate) => (
            <CommandItem
              key={candidate.id}
              value={String(candidate.id)}
              keywords={[candidate.appearance.name]}
              onSelect={() => setStep({ kind: "icon", accountId: candidate.id })}
            >
              <AccountMark
                appearance={candidate.appearance}
                providerLabel={candidate.providerLabel}
                size={20}
              />
              {candidate.appearance.name}
            </CommandItem>
          ))}
        {account && step.kind === "icon" && (
          <CommandGroup heading={account.appearance.name}>
            {accountIcons.map((icon) => (
              <CommandItem
                key={icon}
                value={icon}
                keywords={[accountIconName(icon)]}
                onSelect={() => setStep({ kind: "color", accountId: account.id, icon })}
              >
                <AccountMark
                  appearance={{ ...account.appearance, icon }}
                  providerLabel={account.providerLabel}
                  size={20}
                />
                {accountIconName(icon)}
                {account.appearance.icon === icon && <CommandShortcut>Current</CommandShortcut>}
              </CommandItem>
            ))}
          </CommandGroup>
        )}
        {account && step.kind === "color" && (
          <CommandGroup heading={`${account.appearance.name} · ${accountIconName(step.icon)}`}>
            {accountColors.map((color) => (
              <CommandItem
                key={color}
                value={color}
                disabled={save.isPending}
                onSelect={() => saveColor(account, step.icon, color)}
              >
                <AccountMark
                  appearance={{ ...account.appearance, icon: step.icon, color }}
                  providerLabel={account.providerLabel}
                  size={20}
                />
                {accountColorName(color)}
                {account.appearance.color === color && account.appearance.icon === step.icon && (
                  <CommandShortcut>Current</CommandShortcut>
                )}
              </CommandItem>
            ))}
          </CommandGroup>
        )}
      </CommandList>
      <footer className="dialog-foot">
        ↑ ↓ to navigate{" "}
        <span>↵ to {step.kind === "color" ? "save" : "select"} · Esc to go back</span>
      </footer>
    </Command>
  );
}
