import { ArrowUpRightIcon, ClockIcon } from "@hotkey/ui/icons";
import type { Theme } from "../../theme/theme";
import { ThemeToggle } from "./theme-toggle";

const LINKS = [
  { label: "Hotkey", href: "https://hotkey.email" },
  { label: "GitHub", href: "https://github.com/hotkeyemail/hotkey" },
];

export function Footer({ theme }: { theme: Theme | null }) {
  return (
    <footer className="mt-12 border-t border-border">
      <div className="mx-auto flex max-w-4xl items-center justify-between gap-4 px-4 py-4 text-sm text-muted-foreground">
        <nav aria-label="Hotkey" className="flex items-center gap-5">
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
          <span className="inline-flex items-center gap-1.5">
            <ClockIcon aria-hidden="true" className="size-4" />
            UTC
          </span>
          <ThemeToggle theme={theme} />
        </div>
      </div>
    </footer>
  );
}
