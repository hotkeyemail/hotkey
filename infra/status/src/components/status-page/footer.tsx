import { ArrowUpRightIcon, ClockIcon } from "@hotkey/ui/icons";
import type { Theme } from "../../theme/theme";
import { CONTAINER } from "./helpers/layout";
import { ThemeToggle } from "./theme-toggle";
import { TimestampTooltip } from "./timestamp-tooltip";

const LINKS = [
  { label: "www", href: "https://hotkey.email" },
  { label: "GitHub", href: "https://github.com/hotkeyemail/hotkey" },
];

export function Footer({ theme, updatedAt }: { theme: Theme | null; updatedAt: string }) {
  return (
    <footer className="border-t border-border">
      <div
        className={`${CONTAINER} flex h-14 items-center justify-between gap-4 text-sm text-muted-foreground`}
      >
        <nav aria-label="Hotkey links" className="flex items-center gap-5">
          {LINKS.map((link) => (
            <a
              key={link.href}
              href={link.href}
              className="inline-flex items-center gap-1 hover:text-foreground"
            >
              {link.label}
              <ArrowUpRightIcon aria-hidden="true" className="size-4" />
            </a>
          ))}
        </nav>
        <div className="flex items-center gap-3">
          <TimestampTooltip value={updatedAt} className="inline-flex items-center gap-1.5">
            <ClockIcon aria-hidden="true" className="size-4" />
            UTC
          </TimestampTooltip>
          <ThemeToggle theme={theme} />
        </div>
      </div>
    </footer>
  );
}
