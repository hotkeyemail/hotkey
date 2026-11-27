import { describe, expect, test } from "bun:test";
import { EditorSelection, EditorState, type Extension, type StateCommand } from "@codemirror/state";
import { keymap } from "@codemirror/view";
import { catalog } from "../shortcuts/core";
import { continueMarkupOnEnter, formattingCommands, markdownEditorExtensions } from "./index";

type Outcome = { doc: string; from: number; to: number; handled: boolean };

/** Runs a command against a document with the selection from..to, without a DOM. */
function run(
  command: StateCommand,
  doc: string,
  from: number,
  to = from,
  extensions: Extension[] = [],
): Outcome {
  let state = EditorState.create({
    doc,
    selection: EditorSelection.single(from, to),
    extensions,
  });
  const handled = command({
    state,
    dispatch: (transaction) => {
      state = transaction.state;
    },
  });
  const { main } = state.selection;
  return { doc: state.doc.toString(), from: main.from, to: main.to, handled };
}

describe("inline formatting", () => {
  test("wraps the selection and keeps it selected", () => {
    const result = run(formattingCommands.toggleBold, "say hello now", 4, 9);
    expect(result).toEqual({ doc: "say **hello** now", from: 6, to: 11, handled: true });
  });

  test("puts the cursor between new markers when nothing is selected", () => {
    const result = run(formattingCommands.toggleItalic, "ab", 1);
    expect(result).toEqual({ doc: "a__b", from: 2, to: 2, handled: true });
  });

  test("removes markers that sit just outside the selection", () => {
    const result = run(formattingCommands.toggleBold, "say **hello** now", 6, 11);
    expect(result).toEqual({ doc: "say hello now", from: 4, to: 9, handled: true });
  });

  test("removes markers that are part of the selection", () => {
    const result = run(formattingCommands.toggleInlineCode, "say `hello` now", 4, 11);
    expect(result).toEqual({ doc: "say hello now", from: 4, to: 9, handled: true });
  });

  test("removes an empty pair around the cursor", () => {
    const result = run(formattingCommands.toggleBold, "a****b", 3);
    expect(result).toEqual({ doc: "ab", from: 1, to: 1, handled: true });
  });

  test("toggling italic inside bold text does not strip a bold marker", () => {
    const result = run(formattingCommands.toggleItalic, "**hello**", 2, 7);
    expect(result.doc).toBe("**_hello_**");
  });

  test("formats every selection range", () => {
    let state = EditorState.create({
      doc: "one two",
      extensions: EditorState.allowMultipleSelections.of(true),
      selection: EditorSelection.create([EditorSelection.range(0, 3), EditorSelection.range(4, 7)]),
    });
    formattingCommands.toggleBold({
      state,
      dispatch: (transaction) => {
        state = transaction.state;
      },
    });
    expect(state.doc.toString()).toBe("**one** **two**");
  });
});

describe("links", () => {
  test("leaves the cursor in the empty URL after wrapping the selection", () => {
    const result = run(formattingCommands.insertLink, "see docs now", 4, 8);
    expect(result).toEqual({ doc: "see [docs]() now", from: 11, to: 11, handled: true });
  });

  test("leaves the cursor in the link text when nothing is selected", () => {
    const result = run(formattingCommands.insertLink, "see ", 4);
    expect(result).toEqual({ doc: "see []()", from: 5, to: 5, handled: true });
  });
});

describe("block formatting", () => {
  test("adds and removes bullets across the touched lines", () => {
    const added = run(formattingCommands.toggleBulletedList, "one\ntwo\nthree", 0, 7);
    expect(added.doc).toBe("- one\n- two\nthree");
    const removed = run(formattingCommands.toggleBulletedList, added.doc, 0, 11);
    expect(removed.doc).toBe("one\ntwo\nthree");
  });

  test("numbers items from one and converts bullets instead of nesting", () => {
    const result = run(formattingCommands.toggleNumberedList, "- one\n- two", 0, 11);
    expect(result.doc).toBe("1. one\n2. two");
  });

  test("keeps indentation when converting a list item", () => {
    const result = run(formattingCommands.toggleBulletedList, "    1. nested", 6);
    expect(result.doc).toBe("    - nested");
  });

  test("an ordinary selection that ends at the start of a line leaves that line alone", () => {
    const result = run(formattingCommands.toggleBulletedList, "one\ntwo", 0, 4);
    expect(result.doc).toBe("- one\ntwo");
  });

  test("a cursor on an empty line starts a list", () => {
    const result = run(formattingCommands.toggleBulletedList, "", 0);
    expect(result.doc).toBe("- ");
  });

  test("skips blank lines inside a selection", () => {
    const result = run(formattingCommands.toggleBulletedList, "one\n\ntwo", 0, 8);
    expect(result.doc).toBe("- one\n\n- two");
  });

  test("quotes lines, leaves already quoted lines alone, and unquotes when all are quoted", () => {
    const quoted = run(formattingCommands.toggleQuote, "> one\ntwo", 0, 9);
    expect(quoted.doc).toBe("> one\n> two");
    const unquoted = run(formattingCommands.toggleQuote, quoted.doc, 0, 11);
    expect(unquoted.doc).toBe("one\ntwo");
  });
});

describe("list indentation", () => {
  test("nests and un-nests list items", () => {
    const nested = run(formattingCommands.indentListItem, "- one\n- two", 8);
    expect(nested.doc).toBe("- one\n    - two");
    const flat = run(formattingCommands.outdentListItem, nested.doc, 10);
    expect(flat.doc).toBe("- one\n- two");
  });

  test("never turns an ordinary line into an indented code block", () => {
    const result = run(formattingCommands.indentListItem, "plain text", 2);
    expect(result).toEqual({ doc: "plain text", from: 2, to: 2, handled: false });
  });

  test("outdenting an item that is not nested changes nothing", () => {
    const result = run(formattingCommands.outdentListItem, "- one", 2);
    expect(result.handled).toBe(false);
  });

  test("outdents only as far as one level", () => {
    const result = run(formattingCommands.outdentListItem, "        - deep", 10);
    expect(result.doc).toBe("    - deep");
  });
});

describe("editor configuration", () => {
  const extensions = markdownEditorExtensions({
    label: "Message body",
    placeholderText: "",
    onChange: () => {},
  });

  test("Enter continues a list item and ends the list on an empty item", () => {
    const continued = run(continueMarkupOnEnter, "- one", 5, 5, extensions);
    expect(continued.doc).toBe("- one\n- ");
    const ended = run(continueMarkupOnEnter, "- one\n- ", 8, 8, extensions);
    expect(ended.doc).toBe("- one\n");
  });

  test("numbered lists continue with the next number", () => {
    const continued = run(continueMarkupOnEnter, "1. one", 6, 6, extensions);
    expect(continued.doc).toBe("1. one\n2. ");
  });

  test("the keymap never captures Tab or the send shortcut", () => {
    const state = EditorState.create({ extensions });
    const keys = state.facet(keymap).flat();
    const boundKeys = keys.flatMap((binding) => [
      binding.key,
      binding.mac,
      binding.win,
      binding.linux,
    ]);
    expect(boundKeys).not.toContain("Tab");
    expect(boundKeys).not.toContain("Mod-Enter");
  });
});

describe("shortcut catalog agreement", () => {
  test("every compose formatting command is implemented by the editor", () => {
    const composerCommands = catalog
      .filter((command) => command.contexts.includes("compose") && command.hideFromPalette)
      .map((command) => command.id)
      .sort();
    expect(Object.keys(formattingCommands).sort()).toEqual(composerCommands);
  });
});
