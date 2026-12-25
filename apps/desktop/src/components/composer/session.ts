import {
  COMPOSER_UNSAVED_MESSAGE,
  DraftSaver,
  type DraftSaverOptions,
  EMPTY_DRAFT,
} from "../../lib/composer";
import type { getDraft } from "../../lib/drafts";
import { describeError } from "../../lib/error";
import { describeOutgoingError, type draftReply, type TakeBackRequest } from "../../lib/outgoing";
import type { SendHandoff } from "../../lib/send-handoff";
import type {
  Draft_Serialize,
  OutgoingMessage,
  RestoredDraft_Serialize,
} from "../../lib/tauri/generated/bindings";
import {
  type ComposerControls,
  type ComposerOperation,
  type ComposerReply,
  type ComposerState,
  type DraftStanding,
  IMAGES_LOADING_MESSAGE,
  MESSAGE_HANDLED_MESSAGE,
  NOTHING_OPEN,
  whySendWaits,
} from "./context";
import { ComposerImageRead } from "./helpers/image-read";

type Start = { accountId: number; draftId: string | null; draft: Draft_Serialize };
type StartOptions = { reply?: ComposerReply | null; mustPrepare?: boolean };
type OpenMessage = {
  saver: DraftSaver;
  reply: ComposerReply | null;
  operation: ComposerOperation | null;
  failure: string;
};
export type SessionPorts = Pick<DraftSaverOptions, "save" | "schedule"> & {
  discard: (accountId: number, draftId: string) => Promise<void>;
  getDraft: typeof getDraft;
  draftReply: typeof draftReply;
  takeBack: (request: TakeBackRequest) => Promise<RestoredDraft_Serialize>;
  send: (request: { accountId: number; draftId: string }) => Promise<OutgoingMessage>;
  handoff: SendHandoff;
  account: () => number | null;
  connect: () => void;
  replyView: () => string | null;
  showInDrafts: (accountId: number, keepsReturn?: boolean) => void;
  showReply: () => void;
  leaveDrafts: () => void;
  publish: (state: ComposerState) => void;
};
export type ComposerSession = Omit<ComposerControls, "startNewMessage"> & {
  startNewMessage: () => Promise<void>;
  flush: () => Promise<boolean>;
};

export function createComposerSession(ports: SessionPorts): ComposerSession {
  let current: OpenMessage | null = null;
  let latestRequest = 0;
  const imageRead = new ComposerImageRead();
  /**
   * Messages being sent, discarded or moved, which another message may have replaced since,
   * with the draft each began as. A move changes the draft before its earlier copy is gone.
   */
  const handled = new Map<OpenMessage, string | null>();
  /** Failures of messages that were no longer open, shown when their draft is opened again. */
  const lateFailures = new Map<string, string>();

  /**
   * Starts a request to open or finish a message, so an earlier open still being prepared
   * no longer replaces anything. Requests are numbered because comparing the open message
   * misses one that was opened and closed again meanwhile.
   */
  function supersedeEarlierOpens(): () => boolean {
    latestRequest += 1;
    const request = latestRequest;
    return () => request !== latestRequest;
  }

  function stateOf({ saver, reply, operation, failure }: OpenMessage): ComposerState {
    const composer = saver.snapshot();
    return {
      composer,
      reply,
      operation,
      failure,
      imagesLoading: imageRead.pending(composer.key),
    };
  }

  function draftStanding(accountId: number, draftId: string): DraftStanding {
    const key = draftKey(accountId, draftId);
    for (const [message, beganAs] of handled) {
      if (beganAs === key || messageKey(message) === key) {
        return "handled";
      }
    }
    return current !== null && messageKey(current) === key ? "open" : "stored";
  }

  function publish(message: OpenMessage) {
    if (current === message) {
      ports.publish(stateOf(message));
    }
  }

  /**
   * Runs one operation on a message. Its progress and failure stay with that message, so
   * they outlive the panel and never reach a message opened meanwhile.
   */
  async function handle(
    message: OpenMessage,
    operation: ComposerOperation,
    work: () => Promise<string | null>,
    describeFailure: (error: unknown) => string,
  ): Promise<string | null> {
    if (message.operation !== null) {
      return MESSAGE_HANDLED_MESSAGE;
    }
    message.operation = operation;
    message.failure = "";
    handled.set(message, messageKey(message));
    publish(message);
    const failure = await work().catch(describeFailure);
    message.operation = null;
    message.failure = failure ?? "";
    handled.delete(message);
    const key = messageKey(message);
    if (failure !== null && current !== message && key !== null) {
      lateFailures.set(key, failure);
    }
    publish(message);
    return failure;
  }

  async function flush(): Promise<boolean> {
    const message = current;
    const saved = await imageRead.flush(
      message?.saver.snapshot().key,
      async () => (await message?.saver.flush()) ?? true,
    );
    return saved && current === message;
  }

  function install(start: Start, reply: ComposerReply | null) {
    const saver = new DraftSaver({
      ...start,
      save: ports.save,
      discard: ports.discard,
      schedule: ports.schedule,
      onChange: () => publish(message),
    });
    const message: OpenMessage = { saver, reply, operation: null, failure: "" };
    if (start.draftId !== null) {
      const key = draftKey(start.accountId, start.draftId);
      message.failure = lateFailures.get(key) ?? "";
      lateFailures.delete(key);
    }
    current?.saver.dispose();
    current = message;
    publish(message);
    if (reply === null) {
      ports.showInDrafts(start.accountId, start.draftId === null);
    } else {
      ports.showReply();
    }
  }

  function forget() {
    current?.saver.dispose();
    current = null;
    ports.publish(NOTHING_OPEN);
  }

  async function saveCurrent(superseded: () => boolean): Promise<string | null> {
    let message: OpenMessage | null;
    let settled: boolean;
    do {
      message = current;
      settled = await flush();
    } while (current !== message && !superseded());
    if (imageRead.pending(current?.saver.snapshot().key)) {
      return IMAGES_LOADING_MESSAGE;
    }
    return settled ? null : COMPOSER_UNSAVED_MESSAGE;
  }

  async function startFrom(
    prepare: () => Promise<Start>,
    describeFailure: (error: unknown) => string,
    { reply = null, mustPrepare = false }: StartOptions = {},
  ): Promise<string | null> {
    const superseded = supersedeEarlierOpens();
    const unsaved = await saveCurrent(superseded);
    // A superseded open replaces nothing, but its preparation may be an Undo that has to run.
    if (superseded() && !mustPrepare) {
      return null;
    }
    if (unsaved !== null && !superseded()) {
      return unsaved;
    }
    let start: Start;
    try {
      start = await prepare();
    } catch (error) {
      return superseded() && !mustPrepare ? null : describeFailure(error);
    }
    if (superseded()) {
      return null;
    }
    const unsavedNow = await saveCurrent(superseded);
    if (superseded()) {
      return null;
    }
    if (unsavedNow !== null) {
      return unsavedNow;
    }
    install(start, reply);
    return null;
  }

  return {
    flush,
    draftStanding,
    setImageReadPending(key, pending) {
      if (current?.saver.snapshot().key === key) {
        imageRead.set(key, pending);
        publish(current);
      }
    },

    async startNewMessage() {
      const accountId = ports.account();
      if (accountId === null) {
        ports.connect();
        return;
      }
      const open = current;
      const failure = await startFrom(
        async () => ({ accountId, draftId: null, draft: EMPTY_DRAFT }),
        describeError,
      );
      if (failure === COMPOSER_UNSAVED_MESSAGE && open && current === open) {
        ports.showInDrafts(open.saver.snapshot().accountId, true);
      }
    },
    startMessage(fields) {
      const accountId = ports.account();
      if (accountId === null) {
        ports.connect();
        return Promise.resolve(null);
      }
      return startFrom(
        async () => ({ accountId, draftId: null, draft: { ...EMPTY_DRAFT, ...fields } }),
        describeError,
      );
    },

    startReply(target, mode) {
      const { accountId, messageId } = target;

      const view = ports.replyView();
      const reply = view === null ? null : { view, target };
      return startFrom(
        async () => ({
          accountId,
          draftId: null,
          draft: await ports.draftReply(accountId, messageId, mode),
        }),
        describeOutgoingError,
        { reply },
      );
    },

    async openDraft(accountId, draftId) {
      if (current !== null && messageKey(current) === draftKey(accountId, draftId)) {
        supersedeEarlierOpens();
        ports.showInDrafts(accountId);
        return null;
      }
      if (draftStanding(accountId, draftId) === "handled") {
        return MESSAGE_HANDLED_MESSAGE;
      }
      return startFrom(
        async () => ({ accountId, draftId, draft: await ports.getDraft(accountId, draftId) }),
        describeError,
      );
    },

    takeBack(accountId, outgoingId, action) {
      return startFrom(
        async () => {
          const restored = await ports.takeBack({ accountId, outgoingId, action });
          ports.handoff.takenBack(accountId, outgoingId);
          return { accountId, draftId: restored.id, draft: restored.draft };
        },
        describeOutgoingError,
        { mustPrepare: true },
      );
    },

    edit(changes) {
      const saver = current?.saver;
      if (saver) {
        saver.edit({ ...saver.snapshot().draft, ...changes });
      }
    },

    async changeSender(accountId) {
      const message = current;
      if (!message) {
        return null;
      }
      const { saver } = message;
      return handle(
        message,
        "changingSender",
        async () =>
          saver.snapshot().draft.inReplyTo === null
            ? saver.changeAccount(accountId)
            : "A reply is sent from the account it answers.",
        describeError,
      );
    },

    async saveNow() {
      return (await current?.saver.flush()) ?? true;
    },

    async ensureStored() {
      return (await current?.saver.ensureStored()) ?? null;
    },

    async send() {
      const message = current;
      if (!message || whySendWaits(stateOf(message)) !== undefined) {
        return;
      }
      supersedeEarlierOpens();
      const { saver } = message;
      await handle(
        message,
        "sending",
        async () => {
          const draftId = await saver.ensureStored();
          if (draftId === null) {
            return "Nothing was sent: the message could not be saved first.";
          }
          const { key, accountId } = saver.snapshot();
          if (imageRead.pending(key)) {
            return IMAGES_LOADING_MESSAGE;
          }
          const queued = await ports.send({ accountId, draftId });
          if (current === message) {
            forget();
            ports.leaveDrafts();
          }
          ports.handoff.show({ accountId, queued, replacesEarlier: true });
          return null;
        },
        describeOutgoingError,
      );
    },

    async close() {
      const message = current;
      if (message && message.operation !== null) {
        return;
      }
      const superseded = supersedeEarlierOpens();
      const unsaved = await saveCurrent(superseded);
      if (unsaved === null && current === message) {
        forget();
        ports.leaveDrafts();
      }
    },

    closeWithoutSaving() {
      supersedeEarlierOpens();
      forget();
      ports.leaveDrafts();
    },

    async discard({ stay = false } = {}) {
      const message = current;
      if (!message) {
        return null;
      }
      const { saver } = message;
      return handle(
        message,
        "discarding",
        async () => {
          supersedeEarlierOpens();
          const draftId = await saver.settle();
          if (draftId !== null) {
            await ports.discard(saver.snapshot().accountId, draftId);
          }
          if (current === message) {
            forget();
            if (!stay) {
              ports.leaveDrafts();
            }
          }
          return null;
        },
        describeError,
      );
    },
  };
}

function messageKey({ saver }: OpenMessage): string | null {
  const { accountId, draftId } = saver.snapshot();
  return draftId === null ? null : draftKey(accountId, draftId);
}

function draftKey(accountId: number, draftId: string): string {
  return `${accountId}/${draftId}`;
}
