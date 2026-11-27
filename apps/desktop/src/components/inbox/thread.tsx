import { Button } from "@hotkey/ui";
import { useQuery } from "@tanstack/react-query";
import { useRef, useState } from "react";
import { draftFromMailto } from "../../lib/composer";
import { expansionFor, threadQuery } from "../../lib/conversations";
import { describeError } from "../../lib/error";
import { isContextMenuKey, popUpMenu } from "../../lib/native-menu";
import type { EmailAddress, MessageDetail, ReplyMode } from "../../lib/tauri/generated/bindings";
import { useComposerControls } from "../composer/hooks/use-composer-controls";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { MessageAttachments } from "./attachments";
import { EmailHtml } from "./email-html";
import { useOpenLink } from "./hooks/use-open-link";
import { useRequestMessageBody } from "./hooks/use-request-message-body";
import { useThreadReady } from "./hooks/use-thread-ready";
import {
  bodyPreview,
  messageTime,
  recipientLabel,
  senderAddress,
  senderName,
} from "./presentation";
import { SenderAvatar } from "./sender-avatar";

type ThreadViewProps = {
  accountId: number;
  threadId: number;
  /** The newest message's subject, shown at once while the thread loads. */
  subject: string;
  /** Called once the conversation is loaded and its open messages have loaded and are sized. */
  onReady?: () => void;
};

const noMessages: MessageDetail[] = [];

/**
 * An open conversation: every message of the thread, oldest first. The newest and the unread
 * messages start open and the others collapse to one line; any message can be opened or closed.
 */
export function ThreadView({ accountId, threadId, subject, onReady }: ThreadViewProps) {
  const thread = useQuery(threadQuery(accountId, threadId));
  const messages = thread.data ?? noMessages;
  const [choices, setChoices] = useState<ReadonlyMap<number, boolean>>(new Map());
  const expansion = expansionFor(choices, messages);
  if (expansion !== choices) {
    setChoices(expansion);
  }

  const setFrameReady = useThreadReady({
    accountId,
    loaded: !thread.isPending,
    messages,
    expansion,
    onReady,
  });

  function toggle(messageId: number) {
    setChoices((previous) => {
      const current = expansionFor(previous, messages);
      return new Map(current).set(messageId, !current.get(messageId));
    });
  }

  return (
    <article className="message-content">
      <h1 data-selectable>{subject}</h1>
      {thread.isPending && (
        <>
          <p role="status" className="sr-only">
            Loading the conversation…
          </p>
          <div className="thread-placeholder" aria-hidden="true" />
        </>
      )}
      {thread.isError && (
        <div role="alert">
          <p>{describeError(thread.error)}</p>
          <Button variant="outline" onClick={() => void thread.refetch()}>
            Try again
          </Button>
        </div>
      )}
      <p className="thread-summary">
        {messages.length > 1 ? `${messages.length} messages in this conversation` : null}
      </p>
      <ol className="thread-messages">
        {messages.map((message) => (
          <ThreadMessage
            key={message.id}
            accountId={accountId}
            threadId={threadId}
            subject={subject}
            message={message}
            expanded={expansion.get(message.id) ?? false}
            toggle={() => toggle(message.id)}
            onFrameReadyChange={(frameReady) => setFrameReady(message.id, frameReady)}
          />
        ))}
      </ol>
    </article>
  );
}

type ThreadMessageProps = {
  accountId: number;
  threadId: number;
  subject: string;
  message: MessageDetail;
  expanded: boolean;
  toggle: () => void;
  /** Whether the message's HTML frame has loaded and has its height. */
  onFrameReadyChange: (ready: boolean) => void;
};

/** One message of the thread: a header that opens and closes it, and its text when open. */
function ThreadMessage({
  accountId,
  threadId,
  subject,
  message,
  expanded,
  toggle,
  onFrameReadyChange,
}: ThreadMessageProps) {
  const { startReply } = useComposerControls();
  const [replyProblem, setReplyProblem] = useState<string | null>(null);

  async function reply(mode: ReplyMode) {
    setReplyProblem(null);
    setReplyProblem(
      await startReply({ accountId, threadId, messageId: message.id, subject }, mode),
    );
  }

  function openMenu(anchor?: HTMLElement) {
    void popUpMenu(
      [
        { kind: "item", text: expanded ? "Collapse message" : "Expand message", action: toggle },
        { kind: "separator" },
        { kind: "item", text: "Reply", action: () => void reply("reply") },
        { kind: "item", text: "Reply all", action: () => void reply("all") },
        { kind: "item", text: "Forward", action: () => void reply("forward") },
      ],
      anchor,
    ).catch(() => undefined);
  }

  const received = messageTime(message.receivedAt, "full");
  const address = senderAddress(message.sender);
  const preview = bodyPreview(message.body);
  // A message open from the start appears at once; one the person opens later fades in.
  const openFromStart = useRef(expanded);
  if (!expanded) {
    openFromStart.current = false;
  }
  return (
    <li className="thread-message" data-unread={message.unread}>
      <button
        type="button"
        className="sender-details thread-message-header"
        aria-expanded={expanded}
        onClick={toggle}
        onContextMenu={(event) => {
          event.preventDefault();
          openMenu();
        }}
        onKeyDown={(event) => {
          if (isContextMenuKey(event)) {
            event.preventDefault();
            openMenu(event.currentTarget);
          }
        }}
      >
        <SenderAvatar accountId={accountId} message={message} />
        <span className="sender-identity">
          <strong>
            {message.unread && <span className="sr-only">Unread, </span>}
            {senderName(message.sender)}
          </strong>
          {expanded && address && <span className="sender-address">{address}</span>}
          {!expanded && preview && <span className="sender-address">{preview}</span>}
        </span>
        {received && <time dateTime={received.dateTime}>{received.label}</time>}
      </button>
      {replyProblem && <p role="alert">{replyProblem}</p>}
      {expanded && (
        <div className="thread-message-body" data-fade={!openFromStart.current}>
          <Recipients to={message.to} cc={message.cc} />
          <MessageBody
            accountId={accountId}
            message={message}
            onFrameReadyChange={onFrameReadyChange}
          />
          <MessageAttachments
            accountId={accountId}
            messageId={message.id}
            ready={message.bodyComplete}
          />
        </div>
      )}
    </li>
  );
}

/**
 * The text of an open message. A body that has not downloaded is requested once when the
 * message opens, and can be requested again.
 */
function MessageBody({
  accountId,
  message,
  onFrameReadyChange,
}: {
  accountId: number;
  message: MessageDetail;
  onFrameReadyChange: (ready: boolean) => void;
}) {
  const { stored } = useUiPreferences();
  const bodyMissing = !message.bodyComplete;
  const requestBody = useRequestMessageBody(accountId, message.id, bodyMissing);
  const { startMessage } = useComposerControls();
  const openLink = useOpenLink();
  const [linkProblem, setLinkProblem] = useState<string | null>(null);

  /** A `mailto:` link starts a message here; any other link goes to the browser. */
  async function followLink(href: string) {
    setLinkProblem(null);
    const fields = draftFromMailto(href);
    if (fields) {
      setLinkProblem(await startMessage(fields));
      return;
    }
    openLink.mutate(href, { onError: (error) => setLinkProblem(describeError(error)) });
  }

  return (
    <div className="email-body" data-selectable>
      {message.bodyComplete && message.html && (
        <EmailHtml
          html={message.html}
          remoteImages={stored.values.remoteImages}
          remoteStyles={stored.values.remoteStyles}
          onOpenLink={followLink}
          onReadyChange={onFrameReadyChange}
        />
      )}
      {linkProblem && <p role="alert">{linkProblem}</p>}
      {message.bodyComplete &&
        !message.html &&
        message.body.split("\n\n").map((paragraph, index) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: These plain-text paragraphs have no per-item component state or editable controls.
          <p key={index}>{paragraph}</p>
        ))}
      {bodyMissing && (
        <div role="status">
          <p>This message's body has not downloaded yet.</p>
          <Button
            variant="outline"
            disabled={requestBody.isFetching}
            onClick={() => void requestBody.refetch()}
          >
            Retry download
          </Button>
          {requestBody.isError && <p role="alert">{describeError(requestBody.error)}</p>}
        </div>
      )}
    </div>
  );
}

function Recipients({ to, cc }: { to: EmailAddress[]; cc: EmailAddress[] }) {
  if (to.length === 0 && cc.length === 0) {
    return null;
  }
  return (
    <dl className="message-recipients" data-selectable>
      {to.length > 0 && (
        <>
          <dt>To</dt>
          <dd>{to.map(recipientLabel).join(", ")}</dd>
        </>
      )}
      {cc.length > 0 && (
        <>
          <dt>Cc</dt>
          <dd>{cc.map(recipientLabel).join(", ")}</dd>
        </>
      )}
    </dl>
  );
}
