import { describe, expect, test } from "bun:test";
import { modelRows, openLinkRows } from "../../intelligence/boost";
import { linkSuggestion } from "../../signals";
import { unsubscribeSuggestion } from "../../unsubscribe";
import { type ActionId, actionCatalog, applicable, type Context } from "../core";
import {
  EMPTY_QUERY_ROWS,
  eligibleActions,
  type PaletteSuggestion,
  type RankInput,
  rankActions,
  rankItems,
  settleModelRows,
} from "./index";
import { actionWeights } from "./weights";

const available = () => undefined;
const noChange = (id: ActionId) => (id === "undo" ? "There is no change to undo." : undefined);

function rank(context: Context, query: string, extra: Partial<RankInput> = {}): ActionId[] {
  return rankActions({ context, query, unavailable: noChange, ...extra }).map(
    (action) => action.id,
  );
}

function withoutMessage(id: ActionId): string | undefined {
  return [
    "reply",
    "replyAll",
    "forward",
    "star",
    "archive",
    "trash",
    "spam",
    "toggleRead",
    "moveToFolder",
    "undo",
  ].includes(id)
    ? "No message is selected."
    : undefined;
}

describe("eligibility", () => {
  test("settings exit is offered only in settings", () => {
    for (const context of ["inbox", "list", "reader", "compose", "modal"] as const) {
      expect(eligibleActions(context).some((action) => action.id === "exitSettings")).toBe(false);
    }
    expect(eligibleActions("settings").some((action) => action.id === "exitSettings")).toBe(true);
    expect(eligibleActions("settings").some((action) => action.id === "reply")).toBe(false);
  });

  test("the palette and the keyboard share eligibility", () => {
    for (const context of ["inbox", "list", "reader", "settings", "compose", "modal"] as const) {
      const expected = actionCatalog
        .filter(
          (action) =>
            action.id !== "commands" && !action.hideFromPalette && applicable(action, context),
        )
        .map((action) => action.id)
        .sort();
      expect(
        eligibleActions(context)
          .map((action) => action.id)
          .sort(),
      ).toEqual(expected);
    }
  });

  test("global desktop actions are offered on mail and settings screens without bindings", () => {
    for (const context of ["inbox", "list", "reader", "settings"] as const) {
      const actions = eligibleActions(context);
      expect(actions.some((action) => action.id === "openDeveloperTools")).toBe(true);
      expect(actions.some((action) => action.id === "checkForUpdates")).toBe(true);
      expect(actions.some((action) => action.id === "commands")).toBe(false);
    }
  });
});

describe("empty query", () => {
  test("a selected message gets the actions for it, best first", () => {
    expect(rank("reader", "")).toEqual([
      "archive",
      "reply",
      "remind",
      "toggleRead",
      "star",
      "moveToFolder",
    ]);
  });

  test("movement between messages is never offered before typing", () => {
    for (const id of ["next", "previous", "first", "last", "listTop"] as const) {
      expect(rank("list", "")).not.toContain(id);
    }
  });

  test("actions that cannot run are left out", () => {
    const shown = rank("list", "", { unavailable: withoutMessage });
    expect(shown).not.toContain("reply");
    expect(shown).not.toContain("archive");
    expect(shown.slice(0, 3)).toEqual(["remind", "compose", "search"]);
  });

  test("only a few rows show, and settings leads with leaving settings", () => {
    expect(rank("reader", "").length).toBeLessThanOrEqual(EMPTY_QUERY_ROWS);
    expect(rank("settings", "")[0]).toBe("exitSettings");
  });

  test("the offered filter applies before the row limit", () => {
    const shown = rank("reader", "", { offered: (action) => action.id !== "archive" });
    expect(shown).toHaveLength(EMPTY_QUERY_ROWS);
    expect(shown).not.toContain("archive");
  });

  test("every action has a weight", () => {
    for (const action of actionCatalog) {
      expect(actionWeights[action.id]).toBeGreaterThanOrEqual(0);
    }
  });
});

describe("typed query", () => {
  test("folder workflows are searchable in mail and leave persisted shortcuts unchanged", () => {
    const commands = [
      ["new folder", "createFolder"],
      ["new subfolder", "createSubfolder"],
      ["rename folder", "renameFolder"],
      ["delete folder", "deleteFolder"],
    ] as const;
    for (const [query, actionId] of commands) {
      expect(rank("inbox", query)[0]).toBe(actionId);
      expect(rank("settings", query)).not.toContain(actionId);
      expect(actionCatalog.find((action) => action.id === actionId)).toMatchObject({
        opensPalettePage: true,
      });
      expect(actionCatalog.find((action) => action.id === actionId)?.shortcut).toBeUndefined();
    }
  });

  test("account appearance is edited from Settings instead of command search", () => {
    for (const context of ["inbox", "list", "reader", "settings"] as const) {
      expect(rank(context, "change account icon")).toEqual([]);
    }
  });

  test("movement between messages is found by typing", () => {
    for (const context of ["inbox", "list", "reader"] as const) {
      expect(rank(context, "next message")).toEqual(["next"]);
    }
    expect(rank("settings", "next message")).toEqual([]);
  });

  test("titles, aliases and several words match in any order and case", () => {
    expect(rank("settings", "  DEVTOOLS ")).toEqual(["openDeveloperTools"]);
    expect(rank("inbox", "tools developer")).toEqual(["openDeveloperTools"]);
    expect(rank("inbox", "not-a-command")).toEqual([]);
    expect(rank("settings", "reply")).toEqual([]);
  });

  test("scattered letters still find a command", () => {
    expect(rank("reader", "mkread")).toContain("toggleRead");
  });

  test("an exact title beats a longer one that contains it", () => {
    expect(rank("reader", "reply")[0]).toBe("reply");
    expect(rank("reader", "archive")[0]).toBe("archive");
  });

  test("an alias finds its command below a title match", () => {
    expect(rank("reader", "done")[0]).toBe("archive");
  });

  test("actions that cannot run sink below the ones that can", () => {
    const shown = rank("reader", "re", {
      unavailable: (id) => (id === "reply" ? "No message is selected." : undefined),
    });
    expect(shown).toContain("reply");
    expect(shown.indexOf("reply")).toBe(shown.length - 1);
  });

  test("typing lifts the row limit", () => {
    expect(rank("inbox", "go to").length).toBeGreaterThan(EMPTY_QUERY_ROWS);
  });

  test("a custom title and the catalog title both stay searchable", () => {
    const titles = { showAccount2: "Show Work" };
    expect(rank("inbox", "work", { titles })).toContain("showAccount2");
    expect(rank("inbox", "account 2", { titles })).toContain("showAccount2");
    const named = rankActions({ context: "inbox", query: "work", unavailable: available, titles });
    expect(named.find((action) => action.id === "showAccount2")?.title).toBe("Show Work");
  });

  test("the displayed account name is searchable and the numbered alias still works", () => {
    const titles = { showAccount2: "Show Personal-Zebra-482" };
    expect(rank("inbox", "personal-zebra-482", { titles })).toEqual(["showAccount2"]);
    const named = rankActions({
      context: "inbox",
      query: "account 2",
      unavailable: available,
      titles,
    });
    expect(named.find((action) => action.id === "showAccount2")?.title).toBe(
      "Show Personal-Zebra-482",
    );
  });

  test("mark as read and unread are one row, so the palette never lists both", () => {
    expect(rank("reader", "mark as")).not.toContain("markRead");
    expect(rank("reader", "mark as")).not.toContain("markUnread");
    expect(rank("reader", "unread")).toContain("toggleRead");
  });

  test("archive is titled mark done and found by either word, showing the alias used", () => {
    const byAlias = rankActions({
      context: "reader",
      query: "archive",
      unavailable: noChange,
    });
    expect(byAlias[0]?.id).toBe("archive");
    expect(byAlias[0]?.title).toBe("Mark done");
    expect(byAlias[0]?.matchedAlias).toBe("Archive");
    const byTitle = rankActions({ context: "reader", query: "done", unavailable: noChange });
    expect(byTitle[0]?.id).toBe("archive");
    expect(byTitle[0]?.matchedAlias).toBeUndefined();
  });

  test("a state title replaces the catalog title and the catalog words still find it", () => {
    const titles = { toggleRead: "Mark as unread" };
    const shown = rankActions({
      context: "reader",
      query: "unread",
      unavailable: noChange,
      titles,
    });
    expect(shown.find((action) => action.id === "toggleRead")?.title).toBe("Mark as unread");
    expect(rank("reader", "read or unread", { titles })).toContain("toggleRead");
  });
});

describe("undo", () => {
  test("it leads the empty palette while there is a change to undo", () => {
    expect(rank("reader", "", { unavailable: available })[0]).toBe("undo");
  });

  test("it is absent from the empty palette when there is nothing to undo", () => {
    expect(rank("reader", "")).not.toContain("undo");
  });
});

describe("suggestions", () => {
  const code: PaletteSuggestion = {
    id: "verification-code:482913",
    title: "Copy OTP code 482913",
    evidence: "Your code is 482913",
    confidence: 90,
    keywords: ["code", "verification", "otp", "copy"],
  };
  const items = (query: string, suggestions: PaletteSuggestion[], extra: Partial<RankInput> = {}) =>
    rankItems({ context: "reader", query, unavailable: noChange, suggestions, ...extra });
  const labels = (query: string, suggestions: PaletteSuggestion[]) =>
    items(query, suggestions).map((item) =>
      item.kind === "suggestion" ? item.suggestion.id : item.action.id,
    );

  test("a detected code leads the empty palette and the limit still applies", () => {
    const shown = labels("", [code]);
    expect(shown[0]).toBe(code.id);
    expect(shown).toHaveLength(EMPTY_QUERY_ROWS);
    expect(shown.slice(1, 3)).toEqual(["archive", "reply"]);
  });

  test("without suggestions the rows are the actions alone", () => {
    expect(labels("", [])).toEqual(rank("reader", ""));
  });

  test("typing finds a suggestion by its title or its keywords", () => {
    for (const query of ["copy code", "otp", "verification", "482913", "cpy"]) {
      expect(labels(query, [code])).toContain(code.id);
    }
    expect(labels("archive", [code])).not.toContain(code.id);
    expect(labels("archive", [code])[0]).toBe("archive");
  });

  test("a suggestion keeps its evidence for the row", () => {
    const found = items("code", [code]).find((item) => item.kind === "suggestion");
    expect(found?.kind === "suggestion" && found.suggestion.evidence).toBe(code.evidence);
  });

  test("a more confident suggestion ranks first", () => {
    const weaker = {
      ...code,
      id: "verification-code:111111",
      title: "Copy OTP code 111111",
      confidence: 65,
    };
    expect(labels("", [weaker, code]).slice(0, 2)).toEqual([code.id, weaker.id]);
  });
});

describe("message rows", () => {
  const offered = (...rows: (PaletteSuggestion | undefined)[]) =>
    rankItems({
      context: "reader",
      query: "",
      unavailable: available,
      suggestions: rows.filter((row) => row !== undefined),
    }).map((item) => (item.kind === "suggestion" ? item.suggestion.id : item.action.id));
  const link = linkSuggestion({ url: "https://example.com/a", label: "Verify email" });
  const model = modelRows({
    kind: "openLink",
    value: "https://example.com/b",
    evidence: "Read more",
  }).openLink;

  test("unsubscribe leads a newsletter, above its links and every command", () => {
    const unsubscribe = unsubscribeSuggestion("oneClick");
    expect(offered(...openLinkRows(link, model, true), unsubscribe).slice(0, 4)).toEqual([
      "unsubscribe",
      "intent-link:https://example.com/b",
      "open-link:https://example.com/a",
      "undo",
    ]);
  });

  test("a clear link leads when nothing else is offered", () => {
    expect(offered(...openLinkRows(link, undefined, false)).slice(0, 2)).toEqual([
      "open-link:https://example.com/a",
      "undo",
    ]);
  });
});

describe("model boosts", () => {
  const suggestion = (extra: Partial<PaletteSuggestion> = {}): PaletteSuggestion => ({
    id: "verification-code:123456",
    title: "Copy OTP code 123456",
    evidence: "code is 123456",
    confidence: 90,
    keywords: ["code"],
    ...extra,
  });
  const first = (suggestions: PaletteSuggestion[], extra: Partial<RankInput> = {}) => {
    const [top] = rankItems({
      context: "list",
      query: "",
      unavailable: available,
      suggestions,
      ...extra,
    });
    return top;
  };

  test("a payload boost puts the row first", () => {
    const boosted = suggestion({ boost: 300 });
    expect(first([boosted])).toEqual({ kind: "suggestion", suggestion: boosted });
  });

  test("an action boost raises that command only", () => {
    expect(rank("list", "")[0]).not.toBe("forward");
    const boosted = rank("list", "", { actionBoosts: { forward: 200 } });
    expect(boosted[0]).toBe("forward");
    expect(boosted.slice(1)).toEqual(
      rank("list", "")
        .filter((id) => id !== "forward")
        .slice(0, 5),
    );
  });

  test("settling keeps boosts and model rows from the open palette only", () => {
    const opened = [suggestion({ boost: 300 })];
    const late = suggestion({ id: "intent-link:https://a.example", fromModel: true, boost: 300 });
    const live = [suggestion({ boost: 300 }), late];
    expect(settleModelRows(live, opened).map((row) => row.id)).toEqual([
      "verification-code:123456",
    ]);
    const unboostedAtOpen = settleModelRows([suggestion({ boost: 300 })], []);
    expect(unboostedAtOpen[0]?.boost).toBeUndefined();
    expect(settleModelRows([late], [late])).toEqual([late]);
  });
});
