import {
  type ChangeSpec,
  EditorSelection,
  type EditorState,
  type Line,
  type SelectionRange,
  type StateCommand,
} from "@codemirror/state";
import type { CommandId } from "../shortcuts/core";

/** Composer formatting commands. Each is a catalog command that acts on the focused editor. */
export type FormattingCommandId = Extract<
  CommandId,
  | "toggleBold"
  | "toggleItalic"
  | "insertLink"
  | "toggleInlineCode"
  | "toggleBulletedList"
  | "toggleNumberedList"
  | "toggleQuote"
  | "indentListItem"
  | "outdentListItem"
>;

// Four spaces nest both "- " (content offset 2) and "1. " (content offset 3) items
// without reaching the four extra spaces that would turn a nested line into code.
const LIST_INDENT = "    ";
const BULLET_ITEM = /^(\s*)[-*+]\s+/;
const NUMBERED_ITEM = /^(\s*)\d{1,9}[.)]\s+/;
const QUOTED_LINE = /^(\s{0,3})>\s?/;
const LEADING_INDENT = /^( {1,4}|\t)/;

// Italic uses "_" so it never looks like half of a "**" bold marker.
const BOLD_MARKER = "**";
const ITALIC_MARKER = "_";
const CODE_MARKER = "`";

/**
 * Wraps each selection in the marker, or removes the marker when the selection is
 * already wrapped, whether the markers sit inside or just outside the selection.
 */
function toggleInlineMarker(marker: string): StateCommand {
  return ({ state, dispatch }) => {
    const changes = state.changeByRange((range) => toggleMarkerAroundRange(state, range, marker));
    dispatch(state.update(changes, { scrollIntoView: true, userEvent: "input.format" }));
    return true;
  };
}

function toggleMarkerAroundRange(state: EditorState, range: SelectionRange, marker: string) {
  const { from, to } = range;
  const markerLength = marker.length;
  const selectedText = state.doc.sliceString(from, to);
  const textBefore = state.doc.sliceString(Math.max(0, from - markerLength), from);
  const textAfter = state.doc.sliceString(to, Math.min(state.doc.length, to + markerLength));

  const markersOutsideSelection = textBefore === marker && textAfter === marker;
  if (markersOutsideSelection) {
    return {
      changes: [
        { from: from - markerLength, to: from },
        { from: to, to: to + markerLength },
      ],
      range: EditorSelection.range(from - markerLength, to - markerLength),
    };
  }

  const markersInsideSelection =
    selectedText.length >= markerLength * 2 &&
    selectedText.startsWith(marker) &&
    selectedText.endsWith(marker);
  if (markersInsideSelection) {
    return {
      changes: [
        { from, to: from + markerLength },
        { from: to - markerLength, to },
      ],
      range: EditorSelection.range(from, to - markerLength * 2),
    };
  }

  // For an empty selection this leaves the cursor between the new markers.
  return {
    changes: [
      { from, insert: marker },
      { from: to, insert: marker },
    ],
    range: EditorSelection.range(from + markerLength, to + markerLength),
  };
}

/**
 * Turns the selection into link text and leaves the cursor inside the empty URL
 * parentheses. With no selection it leaves the cursor inside the link text.
 */
const insertLink: StateCommand = ({ state, dispatch }) => {
  const changes = state.changeByRange((range) => {
    if (range.empty) {
      return {
        changes: { from: range.from, insert: "[]()" },
        range: EditorSelection.cursor(range.from + 1),
      };
    }
    return {
      changes: [
        { from: range.from, insert: "[" },
        { from: range.to, insert: "]()" },
      ],
      range: EditorSelection.cursor(range.to + "[]()".length - 1),
    };
  });
  dispatch(state.update(changes, { scrollIntoView: true, userEvent: "input.format" }));
  return true;
};

type ListKind = "bulleted" | "numbered";

/**
 * Adds the list marker to every touched line, or removes it when all of them already
 * have it. Lines with the other list kind are converted rather than nested.
 */
function toggleList(kind: ListKind): StateCommand {
  const markerPattern = kind === "bulleted" ? BULLET_ITEM : NUMBERED_ITEM;
  return ({ state, dispatch }) => {
    const lines = linesToFormat(state);
    const everyLineHasMarker = lines.every((line) => markerPattern.test(line.text));
    const changes = lines.map((line, index): ChangeSpec => {
      const existingMarker = BULLET_ITEM.exec(line.text) ?? NUMBERED_ITEM.exec(line.text);
      const indentation = leadingWhitespace(line.text);
      const markerStart = line.from + indentation.length;
      if (everyLineHasMarker) {
        return { from: markerStart, to: line.from + (existingMarker?.[0].length ?? 0) };
      }
      const newMarker = kind === "bulleted" ? "- " : `${index + 1}. `;
      const markerEnd = existingMarker ? line.from + existingMarker[0].length : markerStart;
      return { from: markerStart, to: markerEnd, insert: newMarker };
    });
    dispatch(state.update({ changes, scrollIntoView: true, userEvent: "input.format" }));
    return true;
  };
}

/** Quotes every touched line, or removes one quote level when all of them are quoted. */
const toggleQuote: StateCommand = ({ state, dispatch }) => {
  const lines = linesToFormat(state);
  const everyLineQuoted = lines.every((line) => QUOTED_LINE.test(line.text));
  const changes: ChangeSpec[] = [];
  for (const line of lines) {
    const quote = QUOTED_LINE.exec(line.text);
    if (everyLineQuoted && quote) {
      changes.push({ from: line.from + quote[1].length, to: line.from + quote[0].length });
    } else if (!everyLineQuoted && !quote) {
      changes.push({ from: line.from, insert: "> " });
    }
  }
  dispatch(state.update({ changes, scrollIntoView: true, userEvent: "input.format" }));
  return true;
};

/**
 * Nests or un-nests list items only. Indenting a plain paragraph line by four spaces
 * would turn it into a code block, so other lines are left alone.
 */
function shiftListItems(direction: "indent" | "outdent"): StateCommand {
  return ({ state, dispatch }) => {
    const changes: ChangeSpec[] = [];
    for (const line of linesToFormat(state)) {
      const isListItem = BULLET_ITEM.test(line.text) || NUMBERED_ITEM.test(line.text);
      if (!isListItem) {
        continue;
      }
      if (direction === "indent") {
        changes.push({ from: line.from, insert: LIST_INDENT });
        continue;
      }
      const indentation = LEADING_INDENT.exec(line.text);
      if (indentation) {
        changes.push({ from: line.from, to: line.from + indentation[0].length });
      }
    }
    if (changes.length === 0) {
      return false;
    }
    dispatch(state.update({ changes, userEvent: "input.format" }));
    return true;
  };
}

/**
 * Lines touched by any selection, without duplicates. A selection that ends at the
 * very start of a line does not touch that line. Blank lines are skipped unless every
 * touched line is blank, so a cursor on an empty line can still start a list.
 */
function linesToFormat(state: EditorState): Line[] {
  const touched = new Map<number, Line>();
  for (const range of state.selection.ranges) {
    const lastPosition = range.empty ? range.to : Math.max(range.from, range.to - 1);
    const firstLine = state.doc.lineAt(range.from).number;
    const lastLine = state.doc.lineAt(lastPosition).number;
    for (let number = firstLine; number <= lastLine; number++) {
      touched.set(number, state.doc.line(number));
    }
  }
  const lines = [...touched.values()];
  const nonBlankLines = lines.filter((line) => line.text.trim() !== "");
  return nonBlankLines.length > 0 ? nonBlankLines : lines;
}

function leadingWhitespace(text: string): string {
  return /^\s*/.exec(text)?.[0] ?? "";
}

// Declared last: the commands above are `const`s and must exist before they are listed.
export const formattingCommands: Record<FormattingCommandId, StateCommand> = {
  toggleBold: toggleInlineMarker(BOLD_MARKER),
  toggleItalic: toggleInlineMarker(ITALIC_MARKER),
  toggleInlineCode: toggleInlineMarker(CODE_MARKER),
  insertLink,
  toggleBulletedList: toggleList("bulleted"),
  toggleNumberedList: toggleList("numbered"),
  toggleQuote,
  indentListItem: shiftListItems("indent"),
  outdentListItem: shiftListItems("outdent"),
};

/** `Object.keys` is not key-typed; the record above guarantees these are exactly its ids. */
export const formattingCommandIds = Object.keys(formattingCommands) as FormattingCommandId[];
