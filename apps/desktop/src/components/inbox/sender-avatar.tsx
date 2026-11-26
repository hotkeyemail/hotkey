import type { MessageDetail } from "../../lib/tauri/generated/bindings";
import { useSenderLogo } from "./hooks/use-sender-logo";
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
  const { source, markBroken } = useSenderLogo(accountId, message.id, cachedOnly);
  return (
    <span className="sender-avatar" data-logo={source !== null} aria-hidden="true">
      {source ? (
        <img src={source} alt="" draggable={false} onError={() => markBroken(source)} />
      ) : (
        initials(message.sender)
      )}
    </span>
  );
}
