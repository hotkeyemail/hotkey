import { expect, test } from "bun:test";
import { DraftGoneError } from "../drafts";
import { DesktopRequestError } from "../error";
import {
  type ComposerSnapshot,
  DraftSaver,
  EMPTY_DRAFT,
  type SaveDraft,
  type Schedule,
  sameDraft,
  saveStatusLabel,
} from "./index";

const reply = {
  to: "someone@example.test",
  cc: "",
  bcc: "",
  subject: "Re: Hello",
  body: "",
  inReplyTo: 7,
};

/** A scheduler the test fires by hand, so no test waits for a real delay. */
function manualScheduler() {
  let pending: (() => void) | null = null;
  const schedule: Schedule = (callback) => {
    pending = callback;
    return () => {
      pending = null;
    };
  };
  return {
    schedule,
    isWaiting: () => pending !== null,
    fire() {
      const callback = pending;
      pending = null;
      callback?.();
    },
  };
}

/** A save command that records its calls and hands out IDs, like Rust does. */
function recordingSave() {
  const saved: { draftId: string | null; text: string }[] = [];
  const save: SaveDraft = async (draftId, draft) => {
    saved.push({ draftId, text: draft.body });
    return draftId ?? "11";
  };
  return { saved, save };
}

function newSaver(
  options: { draftId?: string | null; draft?: typeof reply; save: SaveDraft },
  scheduler = manualScheduler(),
) {
  const snapshots: ComposerSnapshot[] = [];
  const saver = new DraftSaver({
    accountId: 1,
    draftId: options.draftId ?? null,
    draft: options.draft ?? EMPTY_DRAFT,
    save: options.save,
    onChange: (snapshot) => snapshots.push(snapshot),
    schedule: scheduler.schedule,
  });
  return { saver, scheduler, snapshots };
}

test("typing saves after a pause, not on every keystroke, and only then is it stored", async () => {
  const { saved, save } = recordingSave();
  const { saver, scheduler } = newSaver({ save });

  saver.edit({ ...EMPTY_DRAFT, body: "Dear" });
  saver.edit({ ...EMPTY_DRAFT, body: "Dear Sam" });

  expect(saved).toEqual([]);
  expect(saver.snapshot().status).toBe("saving");
  expect(saver.snapshot().draftId).toBeNull();

  scheduler.fire();
  await saver.settle();

  expect(saved).toEqual([{ draftId: null, text: "Dear Sam" }]);
  expect(saver.snapshot().status).toBe("stored");
  expect(saver.snapshot().draftId).toBe("11");
});

test("a blank message and an untouched reply store nothing", async () => {
  const { saved, save } = recordingSave();
  const blank = newSaver({ save });
  const untouched = newSaver({ save, draft: reply });

  expect(await blank.saver.flush()).toBe(true);
  expect(await untouched.saver.flush()).toBe(true);
  untouched.saver.edit({ ...reply, body: "Thanks" });
  untouched.saver.edit(reply);

  expect(untouched.scheduler.isWaiting()).toBe(false);
  expect(saved).toEqual([]);
  expect(blank.saver.snapshot().status).toBe("idle");
});

test("later saves update the stored draft instead of creating another", async () => {
  const { saved, save } = recordingSave();
  const { saver } = newSaver({ save });

  saver.edit({ ...EMPTY_DRAFT, body: "One" });
  await saver.flush();
  saver.edit({ ...EMPTY_DRAFT, body: "Two" });
  await saver.flush();

  expect(saved).toEqual([
    { draftId: null, text: "One" },
    { draftId: "11", text: "Two" },
  ]);
});

test("a reopened draft is stored already and only changes are saved", async () => {
  const { saved, save } = recordingSave();
  const { saver } = newSaver({ save, draftId: "4", draft: reply });

  expect(saver.snapshot().status).toBe("stored");
  expect(await saver.flush()).toBe(true);
  saver.edit({ ...reply, body: "More" });
  await saver.flush();

  expect(saved).toEqual([{ draftId: "4", text: "More" }]);
});

test("edits made while a save is in flight wait their turn and are saved with the stored ID", async () => {
  const saved: { draftId: string | null; text: string }[] = [];
  let finishFirstSave: () => void = () => undefined;
  const save: SaveDraft = async (draftId, draft) => {
    saved.push({ draftId, text: draft.body });
    if (draftId === null) {
      await new Promise<void>((resolve) => {
        finishFirstSave = resolve;
      });
    }
    return draftId ?? "11";
  };
  const { saver } = newSaver({ save });

  saver.edit({ ...EMPTY_DRAFT, body: "One" });
  const firstFlush = saver.flush();
  await Promise.resolve();
  expect(saved).toHaveLength(1);
  saver.edit({ ...EMPTY_DRAFT, body: "Two" });
  const secondFlush = saver.flush();
  finishFirstSave();
  await Promise.all([firstFlush, secondFlush]);

  expect(saved).toEqual([
    { draftId: null, text: "One" },
    { draftId: "11", text: "Two" },
  ]);
  expect(saver.snapshot().status).toBe("stored");
});

test("a failed save keeps the text, explains safely, and the next attempt succeeds", async () => {
  let failing = true;
  const save: SaveDraft = async () => {
    if (failing) {
      throw new DesktopRequestError("The local mailbox is unavailable.");
    }
    return "11";
  };
  const { saver } = newSaver({ save });

  saver.edit({ ...EMPTY_DRAFT, body: "Precious text" });
  expect(await saver.flush()).toBe(false);

  expect(saver.snapshot().status).toBe("failed");
  expect(saver.snapshot().failure).toBe("The local mailbox is unavailable.");
  expect(saver.snapshot().draft.body).toBe("Precious text");
  expect(saver.snapshot().draftId).toBeNull();

  failing = false;
  expect(await saver.flush()).toBe(true);
  expect(saver.snapshot().status).toBe("stored");
  expect(saver.snapshot().failure).toBe("");
});

test("unknown failures are never shown raw", async () => {
  const save: SaveDraft = async () => {
    throw new Error("body=private text");
  };
  const { saver } = newSaver({ save });

  saver.edit({ ...EMPTY_DRAFT, body: "Text" });
  await saver.flush();

  expect(saver.snapshot().failure).toBe("The desktop request failed. Retry to reconnect.");
});

test("sending needs a stored draft even when a reply was never edited", async () => {
  const { saved, save } = recordingSave();
  const { saver } = newSaver({ save, draft: reply });

  expect(await saver.ensureStored()).toBe("11");
  expect(await saver.ensureStored()).toBe("11");

  expect(saved).toEqual([{ draftId: null, text: "" }]);
});

test("sending refuses to go on when the draft could not be stored", async () => {
  const save: SaveDraft = async () => {
    throw new DesktopRequestError("Hotkey cannot store this draft.");
  };
  const { saver } = newSaver({ save });

  saver.edit({ ...EMPTY_DRAFT, body: "Text" });

  expect(await saver.ensureStored()).toBeNull();
});

test("a draft that Rust no longer has is stored again as a new one", async () => {
  const saved: (string | null)[] = [];
  const save: SaveDraft = async (draftId) => {
    saved.push(draftId);
    if (draftId === "4") {
      throw new DraftGoneError("gone");
    }
    return "9";
  };
  const { saver } = newSaver({ save, draftId: "4", draft: reply });

  saver.edit({ ...reply, body: "Still mine" });
  expect(await saver.flush()).toBe(true);

  expect(saved).toEqual(["4", null]);
  expect(saver.snapshot().draftId).toBe("9");
});

test("a disposed saver neither saves nor reports", async () => {
  const { saved, save } = recordingSave();
  const { saver, scheduler, snapshots } = newSaver({ save });
  saver.edit({ ...EMPTY_DRAFT, body: "Text" });
  const reportsBefore = snapshots.length;

  saver.dispose();
  scheduler.fire();
  saver.edit({ ...EMPTY_DRAFT, body: "More" });
  await saver.flush();

  expect(saved).toEqual([]);
  expect(snapshots).toHaveLength(reportsBefore);
});

test("the label says Saved only once the provider has the draft as well", () => {
  expect(saveStatusLabel("idle", false)).toBe("");
  expect(saveStatusLabel("saving", false)).toBe("Saving…");
  expect(saveStatusLabel("stored", false)).toBe("Saved on this device");
  expect(saveStatusLabel("stored", true)).toBe("Saved");
  expect(saveStatusLabel("failed", true)).toBe("Not saved");
});

test("drafts are equal only when every field, including the threaded message, matches", () => {
  expect(sameDraft(reply, { ...reply })).toBe(true);
  expect(sameDraft(reply, { ...reply, inReplyTo: null })).toBe(false);
  expect(sameDraft(reply, { ...reply, bcc: "hidden@example.test" })).toBe(false);
});
