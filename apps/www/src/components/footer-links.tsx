import { buttonVariants } from "@hotkey/ui";
import { Link } from "@tanstack/react-router";
import type { CSSProperties } from "react";

const externalLinks = [
  { label: "GITHUB", href: "https://github.com/hotkeyemail/hotkey" },
  { label: "CONTACT", href: "mailto:support@hotkey.email" },
] as const;

const linkClassName = `${buttonVariants({ variant: "ghost-translucent" })} w-fit bg-background/80 font-mono text-sm!`;

export function FooterLinks() {
  return (
    <footer
      style={{ "--delay": "500ms" } as CSSProperties}
      className="rise flex w-full max-w-[650px] flex-wrap justify-center gap-x-6 gap-y-2"
    >
      {externalLinks.map((link) => (
        <a
          key={link.label}
          className={linkClassName}
          href={link.href}
          target="_blank"
          rel="noopener noreferrer"
        >
          {link.label}
        </a>
      ))}
      <Link to="/legal/privacy-policy" className={linkClassName}>
        PRIVACY
      </Link>
      <Link to="/legal/terms-of-service" className={linkClassName}>
        TERMS
      </Link>
    </footer>
  );
}
