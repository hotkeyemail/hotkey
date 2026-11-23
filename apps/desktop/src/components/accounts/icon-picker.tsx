import { Popover, PopoverContent, PopoverTrigger } from "@hotkey/ui";
import { type ComponentProps, useState } from "react";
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
  portalContainer?: ComponentProps<typeof PopoverContent>["container"];
};

/** Keeps the icon grid open while a color popover is centered over the selected icon. */
/** The color popover's inner padding, which the first color is offset by. */
const COLOR_POPOVER_PADDING = 10;

export function AccountIconPicker({
  appearance,
  providerLabel,
  onChange,
  label,
  disabled = false,
  portalContainer,
}: AccountIconPickerProps) {
  const [open, setOpen] = useState(false);
  const [selectedIcon, setSelectedIcon] = useState<AccountIcon | null>(null);

  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        if (!next) {
          setSelectedIcon(null);
        }
      }}
    >
      <PopoverTrigger
        disabled={disabled}
        className="account-tile"
        aria-label={label}
        render={<button type="button" />}
      >
        <AccountMark appearance={appearance} providerLabel={providerLabel} size={16} />
      </PopoverTrigger>
      <PopoverContent
        container={portalContainer}
        align="start"
        className="icon-popover"
        aria-label="Choose an account icon"
      >
        <ul className="identity-grid" aria-label="Icons">
          {accountIcons.map((icon) => (
            <li key={icon}>
              <Popover
                open={selectedIcon === icon}
                onOpenChange={(next) => setSelectedIcon(next ? icon : null)}
              >
                <PopoverTrigger
                  className="identity-cell"
                  aria-label={accountIconName(icon)}
                  title={accountIconName(icon)}
                  aria-pressed={appearance.icon === icon}
                  render={<button type="button" />}
                >
                  <AccountMark
                    appearance={{ ...appearance, icon }}
                    providerLabel={providerLabel}
                    size={20}
                  />
                </PopoverTrigger>
                <PopoverContent
                  container={portalContainer}
                  side="bottom"
                  align="start"
                  // Grows down and to the right, with its first color over the clicked icon.
                  sideOffset={({ anchor }) => -anchor.height - COLOR_POPOVER_PADDING}
                  alignOffset={-COLOR_POPOVER_PADDING}
                  collisionAvoidance={{ side: "shift", align: "shift" }}
                  className="color-popover"
                  aria-label={`Color for ${accountIconName(icon)}`}
                >
                  <ul className="identity-grid" aria-label="Colors">
                    {accountColors.map((color) => (
                      <li key={color}>
                        <button
                          type="button"
                          className="identity-cell"
                          aria-label={accountColorName(color)}
                          title={accountColorName(color)}
                          aria-pressed={appearance.color === color && appearance.icon === icon}
                          onClick={() => {
                            onChange({ icon, color });
                            setSelectedIcon(null);
                            setOpen(false);
                          }}
                        >
                          <AccountMark
                            appearance={{ ...appearance, icon, color }}
                            providerLabel={providerLabel}
                            size={20}
                          />
                        </button>
                      </li>
                    ))}
                  </ul>
                </PopoverContent>
              </Popover>
            </li>
          ))}
        </ul>
      </PopoverContent>
    </Popover>
  );
}
