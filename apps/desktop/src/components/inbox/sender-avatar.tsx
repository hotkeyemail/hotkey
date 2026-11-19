import type { EmailAddress } from "../../lib/tauri/generated/bindings";
import { initials } from "./presentation";

/**
 * The sender's initials in a square. Hotkey does not look up brand icons: that would
 * tell a third party which domains the person receives mail from (see the "Sender
 * icons removed" decision).
 */
export function SenderAvatar({ sender }: { sender: EmailAddress }) {
  return (
    <span className="sender-avatar" aria-hidden="true">
      {initials(sender)}
    </span>
  );
}
