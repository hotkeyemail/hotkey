import { Link } from "@tanstack/react-router";
import type { CSSProperties } from "react";
import { TerminalLabel, terminalLinkClassName } from "./terminal-link";

const externalLinks = [
  { label: "GITHUB", href: "https://github.com/hotkeyemail/hotkey" },
  { label: "CONTACT", href: "mailto:support@hotkey.email" },
] as const;

export function FooterLinks() {
  return (
    <footer
      style={{ "--delay": "500ms" } as CSSProperties}
      className="rise flex w-full max-w-[650px] flex-wrap justify-center gap-x-4 gap-y-2"
    >
      {externalLinks.map((link) => (
        <a
          key={link.label}
          className={terminalLinkClassName}
          href={link.href}
          target="_blank"
          rel="noopener noreferrer"
        >
          <TerminalLabel>{link.label}</TerminalLabel>
        </a>
      ))}
      <Link to="/legal/privacy-policy" className={terminalLinkClassName}>
        <TerminalLabel>PRIVACY</TerminalLabel>
      </Link>
      <Link to="/legal/terms-of-service" className={terminalLinkClassName}>
        <TerminalLabel>TERMS</TerminalLabel>
      </Link>
    </footer>
  );
}
