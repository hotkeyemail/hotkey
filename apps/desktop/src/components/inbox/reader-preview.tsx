import type { Message } from "../../lib/tauri/generated/bindings";
import { messageTime, senderAddress, senderName } from "./presentation";
import { SenderAvatar } from "./sender-avatar";

type ReaderPreviewProps = {
  accountId: number;
  message: Message;
};

export function ReaderPreview({ accountId, message }: ReaderPreviewProps) {
  const received = messageTime(message.receivedAt, "full");
  const address = senderAddress(message.sender);
  return (
    <div className="reader-preview" inert aria-hidden="true">
      <article className="message-content">
        <h1>{message.subject}</h1>
        <p className="thread-summary" />
        <ol className="thread-messages">
          <li className="thread-message">
            <div className="sender-details thread-message-header">
              <SenderAvatar accountId={accountId} message={message} />
              <span className="sender-identity">
                <strong>{senderName(message.sender)}</strong>
                {address && <span className="sender-address">{address}</span>}
              </span>
              {received && <time dateTime={received.dateTime}>{received.label}</time>}
            </div>
            <div className="thread-message-body">
              <div className="email-body">
                <p>{message.snippet}</p>
              </div>
            </div>
          </li>
        </ol>
      </article>
    </div>
  );
}
