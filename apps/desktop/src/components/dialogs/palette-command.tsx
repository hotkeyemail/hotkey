import { Command, CommandInput, CommandList } from "@hotkey/ui";
import type { ComponentProps, ReactNode } from "react";

type PaletteCommandProps = {
  label: string;
  icon: ReactNode;
  input: ComponentProps<typeof CommandInput>;
  notice?: ReactNode;
  overlayRef?: (element: HTMLDivElement | null) => void;
  hint?: string;
  children: ReactNode;
};

export function PaletteCommand({
  label,
  icon,
  input,
  notice,
  overlayRef,
  hint = "↵ to select · Esc to go back",
  children,
}: PaletteCommandProps) {
  return (
    <Command label={label} loop shouldFilter={false} disablePointerSelection>
      <div className="palette-search">
        {icon}
        <CommandInput
          autoFocus
          className="h-16 text-base"
          aria-label={label}
          {...input}
          onKeyDown={(event) => {
            input.onKeyDown?.(event);
            if (!event.currentTarget.readOnly && (event.key === "Home" || event.key === "End")) {
              event.stopPropagation();
            }
          }}
        />
        <kbd>esc</kbd>
      </div>
      {notice}
      <CommandList>{children}</CommandList>
      <footer className="dialog-foot">
        ↑ ↓ to navigate <span>{hint}</span>
      </footer>
      {overlayRef && <div ref={overlayRef} />}
    </Command>
  );
}
