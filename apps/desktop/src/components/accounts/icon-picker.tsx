import { Popover, PopoverContent, PopoverTrigger } from "@hotkey/ui";
import { SearchIcon } from "@hotkey/ui/icons";
import { type ReactNode, useRef, useState } from "react";
import {
  accountColorName,
  accountColors,
  accountIconName,
  accountIcons,
} from "../../lib/account-profile";
import type {
  AccountAppearance,
  AccountColor,
  AccountIcon,
} from "../../lib/tauri/generated/bindings";
import { AccountMark } from "../account-mark";

type AccountIconPickerProps = {
  appearance: AccountAppearance;
  providerLabel: string;
  /** Applies the choice as soon as a color is picked. */
  onChange: (change: { icon: AccountIcon; color: AccountColor }) => void;
  /** The tile's accessible name. */
  label: string;
  disabled?: boolean;
  children?: ReactNode;
};

/**
 * The account's icon as a small square. Clicking it opens a popover of icons; choosing one opens
 * a second popover, anchored to the same square, with the colors; choosing a color applies both.
 */
export function AccountIconPicker({
  appearance,
  providerLabel,
  onChange,
  label,
  disabled = false,
}: AccountIconPickerProps) {
  const tile = useRef<HTMLButtonElement>(null);
  const [stage, setStage] = useState<"closed" | "icons" | "colors">("closed");
  const [icon, setIcon] = useState<AccountIcon>(appearance.icon);
  const [filter, setFilter] = useState("");
  const shown = accountIcons.filter((item) =>
    accountIconName(item).toLowerCase().includes(filter.trim().toLowerCase()),
  );

  function chooseIcon(next: AccountIcon) {
    setIcon(next);
    setStage("colors");
  }

  return (
    <>
      <Popover
        open={stage === "icons"}
        onOpenChange={(open) => {
          setFilter("");
          setStage(open ? "icons" : "closed");
        }}
      >
        <PopoverTrigger
          ref={tile}
          disabled={disabled}
          className="account-tile"
          aria-label={label}
          render={<button type="button" />}
        >
          <AccountMark appearance={appearance} providerLabel={providerLabel} size={16} />
        </PopoverTrigger>
        <PopoverContent align="start" className="icon-popover">
          <div className="identity-picker-search">
            <SearchIcon size={14} />
            <input
              value={filter}
              placeholder="Filter…"
              aria-label="Filter icons"
              autoComplete="off"
              onChange={(event) => setFilter(event.target.value)}
              onKeyDown={(event) => {
                const first = shown[0];
                if (event.key === "Enter" && first) {
                  event.preventDefault();
                  chooseIcon(first);
                }
              }}
            />
          </div>
          <ul className="identity-grid" aria-label="Icons">
            {shown.map((item) => (
              <li key={item}>
                <button
                  type="button"
                  className="identity-cell"
                  aria-label={accountIconName(item)}
                  title={accountIconName(item)}
                  aria-pressed={appearance.icon === item}
                  onClick={() => chooseIcon(item)}
                >
                  <AccountMark
                    appearance={{ ...appearance, icon: item }}
                    providerLabel={providerLabel}
                  />
                </button>
              </li>
            ))}
          </ul>
          {shown.length === 0 && <p className="identity-none">No icon matches.</p>}
        </PopoverContent>
      </Popover>
      <Popover
        open={stage === "colors"}
        onOpenChange={(open) => setStage(open ? "colors" : "closed")}
      >
        <PopoverContent align="start" anchor={tile} className="icon-popover">
          <p className="identity-picker-title">Color for {accountIconName(icon)}</p>
          <ul className="identity-grid" aria-label="Colors">
            {accountColors.map((item) => (
              <li key={item}>
                <button
                  type="button"
                  className="identity-cell"
                  aria-label={accountColorName(item)}
                  title={accountColorName(item)}
                  aria-pressed={appearance.color === item && appearance.icon === icon}
                  onClick={() => {
                    setStage("closed");
                    onChange({ icon, color: item });
                  }}
                >
                  <AccountMark
                    appearance={{ ...appearance, icon, color: item }}
                    providerLabel={providerLabel}
                    size={18}
                  />
                </button>
              </li>
            ))}
          </ul>
        </PopoverContent>
      </Popover>
    </>
  );
}
