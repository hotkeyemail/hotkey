import { buttonVariants } from "@hotkey/ui";
import { Link } from "@tanstack/react-router";

const externalLinks = [
  { label: "GITHUB", href: "https://github.com/hotkeyemail/hotkey" },
  { label: "BLUESKY", href: "https://bsky.app/profile/hotkey.email" },
  { label: "X (TWITTER)", href: "https://x.com/hotkeyemail" },
  { label: "CONTACT", href: "mailto:support@hotkey.email" },
] as const;

const linkClassName = `${buttonVariants({ variant: "ghost-translucent" })} w-fit bg-background/80 font-mono text-sm!`;

export function FooterLinks() {
  return (
    <footer className="grid w-full max-w-[650px] grid-cols-2 justify-center gap-x-4 gap-y-2 sm:grid-cols-3">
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
