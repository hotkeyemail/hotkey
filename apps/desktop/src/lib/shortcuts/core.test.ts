import { describe, expect, test } from "bun:test";
import {
  accountNumberOf,
  actionCatalog,
  applicable,
  bindingProblem,
  catalog,
  configurationIssues,
  conflictsFor,
  defaults,
  effectiveBindings,
  eventStroke,
  formatBinding,
  paletteActions,
  presets,
  REPEAT_INTERVAL_MS,
  Resolver,
  type ResolveState,
  repeatDue,
  validateBindings,
} from "./core";

const config = () => structuredClone(defaults);
const list: ResolveState = { context: "list", editing: false, repeat: false, singleKeys: true };
const event = (key: string, extra = {}) => ({
  key,
  metaKey: false,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  isComposing: false,
  ...extra,
});
describe("preset configuration", () => {
  test("every shipped preset is unambiguous and passes policy", () => {
    for (const preset of presets) {
      expect(validateBindings({ ...config(), preset })).toEqual([]);
    }
  });
  test("switching presets retains isolated overrides and explicit removals", () => {
    const value = config();
    value.overrides.superhuman.compose = ["v"];
    value.overrides.gmail.compose = [];
    expect(effectiveBindings(value, "compose")).toEqual(["v"]);
    value.preset = "gmail";
    expect(effectiveBindings(value, "compose")).toEqual([]);
    value.preset = "outlook";
    expect(effectiveBindings(value, "compose")).toEqual(["Mod+n"]);
    value.preset = "superhuman";
    expect(effectiveBindings(value, "compose")).toEqual(["v"]);
  });
  test("rejects duplicate, prefix and overlapping-context bindings", () => {
    const value = config();
    value.overrides.superhuman.compose = ["g"];
    expect(validateBindings(value).some((issue) => issue.includes("conflicts"))).toBe(true);
    expect(conflictsFor(value, "compose", "g")).toContain("inbox");
    expect(conflictsFor(value, "search", "s")).toContain("star");
    expect(conflictsFor(value, "send", "r")).toEqual([]);
  });
  test("permits shared keys in mutually exclusive contexts", () => {
    const value = config();
    value.overrides.superhuman.send = ["Mod+r"];
    value.overrides.superhuman.reply = ["Mod+r"];
    expect(validateBindings(value)).toEqual([]);
  });
  test("load preserves conflicting customizations while disabling ambiguous resolution", () => {
    const value = config();
    value.overrides.superhuman.compose = ["g"];
    value.overrides.superhuman.star = [];
    const original = structuredClone(value);
    expect(configurationIssues(value).length).toBeGreaterThan(0);
    expect(new Resolver().handle("g", list, value).consumed).toBe(false);
    expect(new Resolver().handle("r", list, value).command).toBe("reply");
    expect(value).toEqual(original);
  });
  test("protects editing, focus and OS combinations", () => {
    const compose = catalog.find((command) => command.id === "compose") ?? missingValue();
    for (const binding of [
      "Tab",
      "Escape",
      "Mod+c",
      "Mod+Shift+z",
      "Mod+q",
      "Alt+q",
      "ArrowDown",
      "g  i",
      "mod+k",
    ]) {
      expect(bindingProblem(binding, compose)).not.toBeNull();
    }
    expect(bindingProblem("Mod+Shift+v", compose)).not.toBeNull();
    expect(bindingProblem("Mod+Enter", compose)).toBeNull();
  });
});
describe("keyboard resolution", () => {
  test("sequences report continuation and then resolve", () => {
    const resolver = new Resolver();
    expect(resolver.handle("g", list, config())).toEqual({
      consumed: true,
      pending: ["g g", "g i", "g s", "g t", "g d", "g #", "g !"],
    });
    expect(resolver.handle("i", list, config()).command).toBe("inbox");
    expect(resolver.handle("i", list, config()).consumed).toBe(false);
  });
  test("go-to sequences reach each mailbox and the drafts list", () => {
    const resolver = new Resolver();
    const goTo = (key: string) => {
      resolver.handle("g", list, config());
      return resolver.handle(key, list, config()).command;
    };
    expect(goTo("s")).toBe("goStarred");
    expect(goTo("t")).toBe("goSent");
    expect(goTo("d")).toBe("goDrafts");
    expect(goTo("#")).toBe("goTrash");
    expect(goTo("!")).toBe("goSpam");
  });
  test("the default presets have no binding problems or conflicts", () => {
    expect(configurationIssues(defaults)).toEqual([]);
  });
  test("mismatch is processed normally; Escape and reset cancel", () => {
    const resolver = new Resolver();
    resolver.handle("g", list, config());
    expect(resolver.handle("c", list, config()).command).toBe("compose");
    resolver.handle("g", list, config());
    expect(resolver.handle("Escape", list, config()).consumed).toBe(true);
    expect(resolver.handle("i", list, config()).consumed).toBe(false);
    resolver.handle("g", list, config());
    resolver.reset();
    expect(resolver.handle("i", list, config()).consumed).toBe(false);
  });
  test("typing and modal boundaries protect user input", () => {
    const resolver = new Resolver();
    expect(resolver.handle("c", { ...list, editing: true }, config()).consumed).toBe(false);
    expect(resolver.handle("Mod+k", { ...list, editing: true }, config()).command).toBe("commands");
    expect(resolver.handle("Mod+k", { ...list, context: "modal" }, config()).consumed).toBe(false);
    expect(
      resolver.handle("Mod+Enter", { ...list, context: "compose", editing: true }, config())
        .command,
    ).toBe("send");
  });
  test("plain overrides cannot opt into editable text fields", () => {
    const value = config();
    value.overrides.superhuman.commands = ["v"];
    expect(new Resolver().handle("v", { ...list, editing: true }, value).consumed).toBe(false);
  });
  test("single character opt out retains modified and list navigation", () => {
    const resolver = new Resolver();
    const state = { ...list, singleKeys: false };
    expect(resolver.handle("g", state, config()).consumed).toBe(false);
    expect(resolver.handle("c", state, config()).consumed).toBe(false);
    expect(resolver.handle("Mod+k", state, config()).command).toBe("commands");
    expect(resolver.handle("ArrowDown", state, config()).command).toBe("next");
  });
  test("repeat invokes navigation only and does not advance sequences", () => {
    const resolver = new Resolver();
    const repeat = { ...list, repeat: true };
    expect(resolver.handle("j", repeat, config()).command).toBe("next");
    expect(resolver.handle("c", repeat, config())).toEqual({ consumed: true, command: undefined });
    resolver.handle("g", list, config());
    expect(resolver.handle("i", repeat, config()).command).toBeUndefined();
    expect(resolver.handle("i", list, config()).command).toBe("inbox");
  });
  test("j and k move messages from the whole inbox workspace, including reader and toolbar", () => {
    for (const context of ["inbox", "list", "reader"] as const) {
      expect(new Resolver().handle("j", { ...list, context }, config()).command).toBe("next");
      expect(new Resolver().handle("k", { ...list, context }, config()).command).toBe("previous");
    }
  });
  test("arrow navigation stays local to the focused message list", () => {
    expect(new Resolver().handle("ArrowDown", list, config()).command).toBe("next");
    expect(new Resolver().handle("ArrowUp", list, config()).command).toBe("previous");
    for (const context of ["inbox", "reader"] as const) {
      expect(new Resolver().handle("ArrowDown", { ...list, context }, config()).consumed).toBe(
        false,
      );
      expect(new Resolver().handle("ArrowUp", { ...list, context }, config()).consumed).toBe(false);
    }
  });
  test("j and k never run in text fields, settings, composer or dialogs", () => {
    const states: ResolveState[] = [
      { ...list, editing: true },
      { ...list, context: "settings" },
      { ...list, context: "compose" },
      { ...list, context: "modal" },
    ];
    for (const state of states) {
      expect(new Resolver().handle("j", state, config()).consumed).toBe(false);
      expect(new Resolver().handle("k", state, config()).consumed).toBe(false);
    }
  });
  test("list-only navigation keys cannot be assigned to other commands", () => {
    const reply = catalog.find((command) => command.id === "reply") ?? missingValue();
    const next = catalog.find((command) => command.id === "next") ?? missingValue();
    expect(bindingProblem("ArrowDown", reply)).not.toBeNull();
    expect(bindingProblem("ArrowDown", next)).toBeNull();
    expect(
      bindingProblem("Home", catalog.find((command) => command.id === "first") ?? missingValue()),
    ).toBeNull();
  });
  test("send resolves in the composer, even while typing, and is not unavailable by default", () => {
    const compose = { ...list, context: "compose" as const, editing: true };
    expect(new Resolver().handle("Mod+Enter", compose, config()).command).toBe("send");
    expect(catalog.find((command) => command.id === "send")?.unavailable).toBeUndefined();
  });
  test("Outlook read and undo keys are allowed only for their commands and never in fields", () => {
    const command = (id: string) => catalog.find((item) => item.id === id) ?? missingValue();
    expect(bindingProblem("Mod+t", command("markRead"))).toBeNull();
    expect(bindingProblem("Mod+z", command("undo"))).toBeNull();
    expect(bindingProblem("Mod+t", command("archive"))).not.toBeNull();
    expect(bindingProblem("Mod+z", command("archive"))).not.toBeNull();

    const outlook = { ...config(), preset: "outlook" as const };
    expect(new Resolver().handle("Mod+z", list, outlook).command).toBe("undo");
    expect(new Resolver().handle("Mod+z", { ...list, editing: true }, outlook).consumed).toBe(
      false,
    );
  });
});
describe("layout-aware normalization", () => {
  test("produced punctuation ignores physical Shift position", () => {
    expect(eventStroke(event("?", { shiftKey: true }), true)).toBe("?");
    expect(eventStroke(event("#", { shiftKey: true }), true)).toBe("#");
    expect(eventStroke(event("R", { shiftKey: true }), true)).toBe("Shift+r");
  });
  test("platform modifier is explicit and composition/Option/AltGraph never resolves", () => {
    expect(eventStroke(event("k", { metaKey: true }), true)).toBe("Mod+k");
    expect(eventStroke(event("k", { ctrlKey: true }), false)).toBe("Mod+k");
    expect(eventStroke(event("k", { ctrlKey: true }), true)).toBe("Ctrl+k");
    expect(eventStroke(event("c", { isComposing: true }), true)).toBeNull();
    expect(eventStroke(event("Dead"), true)).toBeNull();
    expect(eventStroke(event("œ", { altKey: true }), true)).toBeNull();
    expect(eventStroke({ ...event("@"), getModifierState: () => true }, false)).toBeNull();
  });
  test("Option or Alt with a digit resolves by the physical key, nothing else with Option does", () => {
    const alt = (key: string, code: string, extra = {}) =>
      eventStroke({ ...event(key, { altKey: true, ...extra }), code }, true);
    expect(alt("¡", "Digit1")).toBe("Alt+1");
    expect(alt("º", "Digit0")).toBe("Alt+0");
    expect(alt("¡", "Digit1", { shiftKey: true })).toBeNull();
    expect(alt("¡", "Digit1", { metaKey: true })).toBeNull();
    expect(alt("å", "KeyA")).toBeNull();
  });
  test("account numbers bind to Alt and digits only for the account commands", () => {
    const show = catalog.find((command) => command.id === "showAccount2");
    const compose = catalog.find((command) => command.id === "compose");
    expect(show && bindingProblem("Alt+2", show)).toBeNull();
    expect(compose && bindingProblem("Alt+2", compose)).not.toBeNull();
    expect(accountNumberOf("showAccount9")).toBe(9);
    expect(accountNumberOf("compose")).toBeUndefined();
  });
  test("labels distinguish combinations and sequences", () => {
    expect(formatBinding("g i")).toBe("G then I");
    expect(formatBinding("Mod+k", false)).toBe("Ctrl + K");
  });
});

describe("shortcut refinements", () => {
  test("Superhuman g g targets the current list from inbox and reader without changing mailbox", () => {
    for (const context of ["list", "inbox", "reader"] as const) {
      const resolver = new Resolver();
      resolver.handle("g", { ...list, context }, config());
      expect(resolver.handle("g", { ...list, context }, config()).command).toBe("listTop");
    }
    expect(new Resolver().handle("g", { ...list, editing: true }, config()).consumed).toBe(false);
  });
  test("Escape exits settings even from an input but never a dialog or composer", () => {
    const resolver = new Resolver();
    expect(
      resolver.handle("Escape", { ...list, context: "settings", editing: true }, config()).command,
    ).toBe("exitSettings");
    for (const context of ["modal", "compose", "inbox"] as const) {
      expect(resolver.handle("Escape", { ...list, context }, config()).consumed).toBe(false);
    }
  });
  test("Outlook desktop Mac bindings resolve and retain native text editing", () => {
    const value = { ...config(), preset: "outlook" as const };
    for (const [stroke, id] of [
      ["Mod+n", "compose"],
      ["Mod+r", "reply"],
      ["Mod+j", "forward"],
      ["Ctrl+e", "archive"],
      ["Backspace", "trash"],
      ["Ctrl+]", "next"],
    ] as const) {
      expect(new Resolver().handle(stroke, list, value).command).toBe(id);
      expect(new Resolver().handle(stroke, { ...list, editing: true }, value).consumed).toBe(false);
    }
    expect(
      new Resolver().handle("Mod+Shift+r", { ...list, context: "reader" }, value).command,
    ).toBe("replyAll");
    expect(
      bindingProblem("Mod+n", catalog.find((command) => command.id === "star") ?? missingValue()),
    ).not.toBeNull();
  });
});

function missingValue(): never {
  throw new Error("Required value is missing; internal invariant violated.");
}

test("sidebar toggle works in all presets while preserving editing and modal shortcuts", () => {
  for (const preset of presets) {
    const settings = { ...config(), preset };
    const resolver = new Resolver();
    expect(resolver.handle("Mod+s", list, settings).command).toBe("toggleSidebar");
    expect(resolver.handle("Mod+s", { ...list, context: "settings" }, settings).command).toBe(
      "toggleSidebar",
    );
    expect(resolver.handle("Mod+s", { ...list, editing: true }, settings).consumed).toBe(false);
    expect(resolver.handle("Mod+s", { ...list, context: "modal" }, settings).consumed).toBe(false);
    expect(resolver.handle("Mod+s", { ...list, repeat: true }, settings).command).toBeUndefined();
  }
});

describe("command palette context and discovery", () => {
  test("settings exit is visible only in settings", () => {
    for (const context of ["inbox", "list", "reader", "compose", "modal"] as const) {
      expect(paletteActions(context, "").some((action) => action.id === "exitSettings")).toBe(
        false,
      );
    }
    expect(paletteActions("settings", "").some((action) => action.id === "exitSettings")).toBe(
      true,
    );
    expect(paletteActions("settings", "").some((action) => action.id === "reply")).toBe(false);
  });
  test("global desktop actions are available on inbox and settings screens without bindings", () => {
    for (const context of ["inbox", "list", "reader", "settings"] as const) {
      const actions = paletteActions(context, "");
      expect(actions.some((action) => action.id === "openDeveloperTools")).toBe(true);
      expect(actions.some((action) => action.id === "checkForUpdates")).toBe(true);
      expect(actions.some((action) => action.id === "commands")).toBe(false);
    }
    expect(paletteActions("inbox", "devtools")[0]?.shortcut).toBeUndefined();
  });
  test("search matches aliases and multiple words regardless of case", () => {
    expect(paletteActions("settings", "  DEVTOOLS ").map((action) => action.id)).toEqual([
      "openDeveloperTools",
    ]);
    expect(paletteActions("inbox", "tools developer").map((action) => action.id)).toEqual([
      "openDeveloperTools",
    ]);
    expect(paletteActions("inbox", "not-a-command")).toEqual([]);
    expect(paletteActions("settings", "reply")).toEqual([]);
  });
  test("message navigation is discoverable wherever the inbox workspace is focused", () => {
    for (const context of ["inbox", "list", "reader"] as const) {
      expect(paletteActions(context, "next message").map((action) => action.id)).toEqual(["next"]);
    }
    expect(paletteActions("settings", "next message")).toEqual([]);
  });
  test("context actions precede global actions with stable ordering", () => {
    expect(paletteActions("settings", "")[0]?.id).toBe("exitSettings");
    const actions = paletteActions("reader", "");
    const firstGlobal = actions.findIndex((action) => action.contexts.includes("global"));
    expect(actions.slice(firstGlobal).every((action) => action.contexts.includes("global"))).toBe(
      true,
    );
  });
  test("palette and keyboard share eligibility and isolate composer/modal contexts", () => {
    for (const context of ["inbox", "list", "reader", "settings", "compose", "modal"] as const) {
      const expected = actionCatalog
        .filter(
          (action) =>
            action.id !== "commands" && !action.hideFromPalette && applicable(action, context),
        )
        .map((action) => action.id)
        .sort();
      expect(
        paletteActions(context, "")
          .map((action) => action.id)
          .sort(),
      ).toEqual(expected);
    }
  });
});

describe("composer formatting commands", () => {
  const composing: ResolveState = {
    context: "compose",
    editing: true,
    repeat: false,
    singleKeys: true,
  };
  const formattingIds = [
    "toggleBold",
    "toggleItalic",
    "insertLink",
    "toggleInlineCode",
    "toggleBulletedList",
    "toggleNumberedList",
    "toggleQuote",
    "indentListItem",
    "outdentListItem",
  ] as const;

  test("default bindings resolve while typing in the composer", () => {
    const expected: Record<string, string> = {
      "Mod+b": "toggleBold",
      "Mod+i": "toggleItalic",
      "Mod+e": "toggleInlineCode",
      "Mod+Shift+k": "insertLink",
      "Mod+]": "indentListItem",
      "Mod+[": "outdentListItem",
    };
    for (const [stroke, command] of Object.entries(expected)) {
      expect(new Resolver().handle(stroke, composing, config())).toEqual({
        consumed: true,
        command,
      });
    }
  });

  test("lists and quotes ship unbound in every preset", () => {
    for (const preset of presets) {
      const configured = { ...config(), preset };
      for (const id of ["toggleBulletedList", "toggleNumberedList", "toggleQuote"] as const) {
        expect(effectiveBindings(configured, id)).toEqual([]);
      }
    }
  });

  test("Mod+K stays inert in the composer so the command palette keeps the key", () => {
    expect(new Resolver().handle("Mod+k", composing, config())).toEqual({ consumed: false });
  });

  test("formatting never resolves outside the composer", () => {
    for (const context of ["inbox", "list", "reader", "settings", "modal"] as const) {
      const result = new Resolver().handle("Mod+b", { ...composing, context }, config());
      expect(result.command).toBeUndefined();
    }
  });

  test("a user can bind a list command and it resolves in the composer", () => {
    const configured = config();
    configured.overrides.superhuman.toggleBulletedList = ["Mod+Shift+l"];
    expect(configurationIssues(configured)).toEqual([]);
    expect(new Resolver().handle("Mod+Shift+l", composing, configured).command).toBe(
      "toggleBulletedList",
    );
  });

  test("native bold and italic keys are exempt only for their own commands", () => {
    const bold = catalog.find((command) => command.id === "toggleBold") ?? missing();
    const italic = catalog.find((command) => command.id === "toggleItalic") ?? missing();
    expect(bindingProblem("Mod+b", bold)).toBeNull();
    expect(bindingProblem("Mod+i", italic)).toBeNull();
    expect(bindingProblem("Mod+i", bold)).not.toBeNull();
    expect(bindingProblem("Mod+b", italic)).not.toBeNull();
  });

  test("formatting commands never appear in the command palette", () => {
    for (const context of ["inbox", "list", "reader", "settings", "compose", "modal"] as const) {
      const ids = paletteActions(context, "").map((action) => action.id);
      for (const id of formattingIds) {
        expect(ids).not.toContain(id);
      }
    }
    expect(paletteActions("compose", "bold")).toEqual([]);
  });

  test("they are catalog entries, so help and the shortcut editor list them", () => {
    for (const id of formattingIds) {
      const command = catalog.find((candidate) => candidate.id === id);
      expect(command?.contexts).toEqual(["compose"]);
      expect(command?.allowInInput).toBe(true);
    }
  });
});

function missing(): never {
  throw new Error("Expected catalog command is missing.");
}

test("account shortcuts work with single-key shortcuts disabled but stay out of text fields", () => {
  const resolver = new Resolver();
  const value = config();
  for (let digit = 0; digit <= 9; digit++) {
    const state = { ...list, singleKeys: false };
    const command = digit === 0 ? "showAllAccounts" : `showAccount${digit}`;
    expect(resolver.handle(`Alt+${digit}`, state, value).command).toBe(command);
    expect(resolver.handle(`Alt+${digit}`, { ...state, editing: true }, value).consumed).toBe(
      false,
    );
  }
});

test("palette filtering and ranking use the displayed account name without losing aliases", () => {
  const titles = { showAccount2: "Show Personal-Zebra-482" };
  expect(paletteActions("inbox", "personal-zebra-482", titles).map((action) => action.id)).toEqual([
    "showAccount2",
  ]);
  expect(
    paletteActions("inbox", "account 2", titles).find((action) => action.id === "showAccount2")
      ?.title,
  ).toBe("Show Personal-Zebra-482");
});

test("a numbered account command stays findable by its number under a name without digits", () => {
  const titles = { showAccount2: "Show Work" };
  const found = paletteActions("inbox", "account 2", titles).find(
    (action) => action.id === "showAccount2",
  );
  expect(found?.title).toBe("Show Work");
});

describe("key repeat rate", () => {
  test("the first repeat after a press is always due", () => {
    expect(repeatDue(null, 500)).toBe(true);
  });
  test("a repeat sooner than the interval is skipped and one at the interval runs", () => {
    expect(repeatDue(1000, 1000 + REPEAT_INTERVAL_MS - 1)).toBe(false);
    expect(repeatDue(1000, 1000 + REPEAT_INTERVAL_MS)).toBe(true);
  });
});
