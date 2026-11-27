import { Button, Kbd, Tooltip, TooltipContent, TooltipTrigger } from "@hotkey/ui";
import type { ReactNode } from "react";

type ToolButtonProps = {
  label: string;
  shortcut?: string;
  pressed?: boolean;
  expanded?: boolean;
  disabled?: boolean;
  wide?: boolean;
  tooltipHost: HTMLElement | null;
  onClick: () => void;
  children: ReactNode;
};

export function ToolButton({
  label,
  shortcut,
  pressed,
  expanded,
  disabled,
  wide,
  tooltipHost,
  onClick,
  children,
}: ToolButtonProps) {
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            variant="ghost"
            size={wide ? "sm" : "icon"}
            className={wide ? "compose-tool compose-tool-wide" : "compose-tool"}
            aria-label={label}
            aria-pressed={pressed}
            aria-expanded={expanded}
            disabled={disabled}
            onMouseDown={(event) => event.preventDefault()}
            onClick={onClick}
          />
        }
      >
        {children}
      </TooltipTrigger>
      <TooltipContent container={tooltipHost} sideOffset={8}>
        {label}
        {shortcut && <Kbd>{shortcut}</Kbd>}
      </TooltipContent>
    </Tooltip>
  );
}
