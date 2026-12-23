import {
  Button,
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
} from "@hotkey/ui";
import { CheckIcon, ChevronLeftIcon } from "@hotkey/ui/icons";
import { useQueryClient } from "@tanstack/react-query";
import { type KeyboardEvent, useState } from "react";
import {
  accountColorName,
  accountColors,
  accountIconName,
  accountIconSaveKey,
  accountIcons,
} from "../../lib/account-profile";
import { describeError } from "../../lib/error";
import type { Account, AccountColor, AccountIcon } from "../../lib/tauri/generated/bindings";
import { AccountMark } from "../shell/account-mark";
import { useSaveAccountIcon } from "./hooks/use-save-account-icon";

const gridColumns = 5;
const arrowOffsets: Record<string, number | undefined> = {
  ArrowLeft: -1,
  ArrowRight: 1,
  ArrowUp: -gridColumns,
  ArrowDown: gridColumns,
};
const vimOffsets: Record<string, number | undefined> = {
  h: -1,
  j: gridColumns,
  k: -gridColumns,
  l: 1,
};

type AccountIconMenuProps = {
  account: Account | undefined;
  /** Runs the save with the picker held open until it settles. */
  holdOpen: (save: () => Promise<void>) => Promise<void>;
  onClose: () => void;
};

export function AccountIconMenu({ account, holdOpen, onClose }: AccountIconMenuProps) {
  const [icon, setIcon] = useState<AccountIcon | null>(null);
  const [active, setActive] = useState("");
  const [query, setQuery] = useState("");
  const queryClient = useQueryClient();
  const save = useSaveAccountIcon();

  function changeStep(nextIcon: AccountIcon | null) {
    setActive("");
    setQuery("");
    setIcon(nextIcon);
  }

  function back() {
    if (queryClient.isMutating({ mutationKey: accountIconSaveKey })) {
      return;
    }
    save.reset();
    if (icon === null) {
      onClose();
    } else {
      changeStep(null);
    }
  }

  function saveColor(accountId: number, selectedIcon: AccountIcon, color: AccountColor) {
    void holdOpen(() =>
      save
        .mutateAsync({ accountId, appearance: { icon: selectedIcon, color } })
        .then(onClose, () => undefined),
    );
  }

  function handleKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    if (event.nativeEvent.isComposing || event.keyCode === 229) {
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      back();
      return;
    }
    const offset = event.ctrlKey ? vimOffsets[event.key] : arrowOffsets[event.key];
    if (
      offset === undefined ||
      query !== "" ||
      !(event.target instanceof HTMLInputElement) ||
      event.altKey ||
      event.metaKey ||
      event.shiftKey
    ) {
      return;
    }
    event.preventDefault();
    const tiles = [...event.currentTarget.querySelectorAll('[cmdk-item][aria-disabled="false"]')];
    const index = tiles.findIndex((tile) => tile.getAttribute("data-value") === active);
    const next = index < 0 ? tiles[0] : tiles[index + offset];
    if (next) {
      setActive(next.getAttribute("data-value") ?? "");
      next.scrollIntoView({ block: "nearest" });
    }
  }

  const label = icon === null ? "Choose an icon" : "Choose a color";
  const choices = account
    ? icon === null
      ? accountIcons.map((choice) => ({
          value: choice,
          name: accountIconName(choice),
          appearance: { ...account.appearance, icon: choice },
          current: account.appearance.icon === choice,
          select: () => changeStep(choice),
        }))
      : accountColors.map((choice) => ({
          value: choice,
          name: accountColorName(choice),
          appearance: { ...account.appearance, icon, color: choice },
          current: account.appearance.icon === icon && account.appearance.color === choice,
          select: () => saveColor(account.id, icon, choice),
        }))
    : [];

  return (
    <Command
      key={label}
      label={label}
      loop
      value={active}
      onValueChange={setActive}
      onKeyDown={handleKeyDown}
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
          aria-label={icon === null ? "Close picker" : "Back to icons"}
        >
          <ChevronLeftIcon />
        </Button>
        <CommandInput
          autoFocus
          className="h-16 text-base"
          aria-label={label}
          placeholder={label}
          readOnly={save.isPending}
          value={query}
          onValueChange={setQuery}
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
      <CommandList className="max-h-[320px]">
        <CommandEmpty>{account ? "No matches." : "This account is unavailable."}</CommandEmpty>
        {account && (
          <CommandGroup
            heading={
              icon === null
                ? account.appearance.name
                : `${account.appearance.name} · ${accountIconName(icon)}`
            }
            className="account-picker-grid"
            style={{ "--account-picker-columns": gridColumns } as React.CSSProperties}
          >
            {choices.map(({ value, name, appearance, current, select }) => (
              <CommandItem
                key={value}
                value={value}
                keywords={[name]}
                disabled={save.isPending}
                onSelect={select}
                aria-label={current ? `${name}, current` : name}
              >
                <AccountMark
                  appearance={appearance}
                  providerLabel={account.providerLabel}
                  size={16}
                />
                <span>{name}</span>
                {current && <CheckIcon className="account-picker-current" aria-hidden="true" />}
              </CommandItem>
            ))}
          </CommandGroup>
        )}
      </CommandList>
      <footer className="dialog-foot">
        {query === "" ? "Arrows or Ctrl+H/J/K/L" : "↑ ↓"} to navigate
        <span>
          ↵ to {icon === null ? "select" : "save"} · Esc to {icon === null ? "close" : "go back"}
        </span>
      </footer>
    </Command>
  );
}
