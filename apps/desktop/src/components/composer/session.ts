import {
  COMPOSER_UNSAVED_MESSAGE,
  DraftSaver,
  type DraftSaverOptions,
  EMPTY_DRAFT,
} from "../../lib/composer";
import type { getDraft } from "../../lib/drafts";
import { describeError } from "../../lib/error";
import { describeOutgoingError, type draftReply, type TakeBackRequest } from "../../lib/outgoing";
import type { Draft_Serialize, RestoredDraft_Serialize } from "../../lib/tauri/generated/bindings";
import type { ComposerControls, ComposerReply, ComposerState } from "./context";
import { ComposerImageRead } from "./helpers/image-read";

type Start = { accountId: number; draftId: string | null; draft: Draft_Serialize };
export type SessionPorts = Pick<DraftSaverOptions, "save" | "schedule"> & {
  discard: (accountId: number, draftId: string) => Promise<void>;
  getDraft: typeof getDraft;
  draftReply: typeof draftReply;
  takeBack: (request: TakeBackRequest) => Promise<RestoredDraft_Serialize>;
  notifySend: ComposerControls["completeSend"];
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
  let current: DraftSaver | null = null;
  const imageRead = new ComposerImageRead();

  async function flush(): Promise<boolean> {
    const saver = current;
    const saved = await imageRead.flush(
      saver?.snapshot().key,
      async () => (await saver?.flush()) ?? true,
    );
    return saved && current === saver;
  }

  function install(start: Start, reply: ComposerReply | null) {
    const saver = new DraftSaver({
      ...start,
      save: ports.save,
      discard: ports.discard,
      schedule: ports.schedule,
      onChange: (composer) => {
        if (current === saver) {
          ports.publish({ composer, reply });
        }
      },
    });
    current?.dispose();
    current = saver;
    ports.publish({ composer: saver.snapshot(), reply });
    if (reply === null) {
      ports.showInDrafts(start.accountId, start.draftId === null);
    } else {
      ports.showReply();
    }
  }

  function forget() {
    current?.dispose();
    current = null;
    ports.publish({ composer: null, reply: null });
  }

  async function saveCurrent(): Promise<string | null> {
    const settled = await flush();
    if (imageRead.pending(current?.snapshot().key)) {
      return "Wait for the images to finish loading.";
    }
    return settled ? null : COMPOSER_UNSAVED_MESSAGE;
  }

  async function startFrom(
    prepare: () => Promise<Start>,
    describeFailure: (error: unknown) => string,
    reply: ComposerReply | null = null,
  ): Promise<string | null> {
    const original = current;
    const unsaved = await saveCurrent();
    if (unsaved !== null) {
      return unsaved;
    }
    let start: Start;
    try {
      start = await prepare();
    } catch (error) {
      return describeFailure(error);
    }
    if (current !== original) {
      return COMPOSER_UNSAVED_MESSAGE;
    }
    const unsavedNow = await saveCurrent();
    if (unsavedNow !== null) {
      return unsavedNow;
    }
    if (current !== original) {
      return COMPOSER_UNSAVED_MESSAGE;
    }
    install(start, reply);
    return null;
  }

  return {
    flush,
    setImageReadPending(key, pending) {
      if (current?.snapshot().key === key) {
        imageRead.set(key, pending);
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
        ports.showInDrafts(open.snapshot().accountId, true);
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
        reply,
      );
    },

    async openDraft(accountId, draftId) {
      const open = current?.snapshot();
      if (open?.accountId === accountId && open.draftId === draftId) {
        ports.showInDrafts(accountId);
        return null;
      }
      return startFrom(
        async () => ({ accountId, draftId, draft: await ports.getDraft(accountId, draftId) }),
        describeError,
      );
    },

    takeBack(accountId, outgoingId, action) {
      return startFrom(async () => {
        const restored = await ports.takeBack({ accountId, outgoingId, action });

        return { accountId, draftId: restored.id, draft: restored.draft };
      }, describeOutgoingError);
    },

    edit(changes) {
      const saver = current;
      if (saver) {
        saver.edit({ ...saver.snapshot().draft, ...changes });
      }
    },

    async changeSender(accountId) {
      const saver = current;
      if (!saver) {
        return null;
      }
      if (saver.snapshot().draft.inReplyTo !== null) {
        return "A reply is sent from the account it answers.";
      }
      return saver.changeAccount(accountId);
    },

    async saveNow() {
      return (await current?.flush()) ?? true;
    },

    async prepareToSend() {
      return (await current?.ensureStored()) ?? null;
    },

    async close() {
      const saver = current;
      const unsaved = await saveCurrent();
      if (unsaved === null && current === saver) {
        forget();
        ports.leaveDrafts();
      }
    },

    closeWithoutSaving() {
      forget();
      ports.leaveDrafts();
    },

    async discard({ stay = false } = {}) {
      const saver = current;
      const draftId = (await saver?.settle()) ?? null;
      if (saver && draftId !== null) {
        try {
          await ports.discard(saver.snapshot().accountId, draftId);
        } catch (error) {
          return describeError(error);
        }
      }
      if (current === saver) {
        forget();
        if (!stay) {
          ports.leaveDrafts();
        }
      }
      return null;
    },

    completeSend(queued, origin) {
      if (current?.snapshot().key === origin.key) {
        forget();
        ports.leaveDrafts();
      }

      ports.notifySend(queued, origin);
    },
  };
}
