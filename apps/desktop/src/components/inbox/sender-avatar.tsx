import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { senderLogoQuery } from "../../lib/sender-logos";
import type { MessageDetail } from "../../lib/tauri/generated/bindings";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { initials } from "./presentation";

type SenderAvatarProps = {
  accountId: number;
  message: Pick<MessageDetail, "id" | "sender">;
  cachedOnly?: boolean;
};

/**
 * The sender's logo when Rust has one, else the sender's initials. A logo that fails to decode falls back to the initials.
 */
export function SenderAvatar({ accountId, message, cachedOnly = false }: SenderAvatarProps) {
  const { stored } = useUiPreferences();
  const enabled = stored.values.senderLogos;
  const logo = useQuery(
    senderLogoQuery({
      accountId,
      messageId: message.id,
      enabled: enabled && !cachedOnly,
    }),
  );
  const [brokenLogo, setBrokenLogo] = useState<string | null>(null);
  // A disabled query keeps its cached data, so the setting is checked again here.
  const source = enabled && logo.data && logo.data !== brokenLogo ? logo.data : null;
  return (
    <span className="sender-avatar" data-logo={source !== null} aria-hidden="true">
      {source ? (
        <img src={source} alt="" draggable={false} onError={() => setBrokenLogo(source)} />
      ) : (
        initials(message.sender)
      )}
    </span>
  );
}
