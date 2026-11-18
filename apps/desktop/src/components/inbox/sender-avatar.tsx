import { useEffect, useState } from "react";
import { cachedIcon, resolveIcon, senderDomain } from "../../lib/sender-icon";
import { initials } from "./presentation";

type Props = {
  sender: string;
  /** When false, always show initials regardless of any cached icon. */
  showIcons: boolean;
};

/**
 * Sender avatar for the message reader.
 *
 * Shows initials until a brand icon is resolved, so the avatar is never blank.
 * The mailbox preloads icons for the visible page, so the icon is usually
 * already known when a message opens.
 *
 * Icon resolution order (see lib/sender-icon):
 *   1. BIMI (future — the provider must expose a trusted logo URL)
 *   2. Google favicon service for the sender's domain
 *   3. Initials fallback
 */
export function SenderAvatar({ sender, showIcons }: Props) {
  const domain = showIcons ? senderDomain(sender) : null;
  const [resolved, setResolved] = useState<{ domain: string; url: string | null } | null>(null);

  useEffect(() => {
    if (!domain || cachedIcon(domain) !== undefined) {
      return;
    }

    let cancelled = false;
    resolveIcon(domain).then((url) => {
      if (!cancelled) {
        setResolved({ domain, url });
      }
    });
    return () => {
      cancelled = true;
    };
  }, [domain]);

  const iconUrl = domain ? knownIconUrl(domain, resolved) : null;

  return (
    <span className="sender-avatar" aria-hidden="true">
      {iconUrl ? (
        <img src={iconUrl} alt="" width={18} height={18} draggable={false} />
      ) : (
        initials(sender)
      )}
    </span>
  );
}

/** Prefers the shared cache, which is current for any domain resolved before this render. */
function knownIconUrl(
  domain: string,
  resolved: { domain: string; url: string | null } | null,
): string | null {
  const cached = cachedIcon(domain);
  if (cached !== undefined) {
    return cached;
  }
  return resolved?.domain === domain ? resolved.url : null;
}
