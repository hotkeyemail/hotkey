import { history, historyKeymap, standardKeymap } from "@codemirror/commands";
import {
  commonmarkLanguage,
  deleteMarkupBackward,
  insertNewlineContinueMarkupCommand,
  markdown,
} from "@codemirror/lang-markdown";
import { syntaxHighlighting } from "@codemirror/language";
import { type Extension, Prec, type StateCommand } from "@codemirror/state";
import { EditorView, keymap, placeholder } from "@codemirror/view";
import { tagHighlighter, tags } from "@lezer/highlight";
import { Autolink, Strikethrough } from "@lezer/markdown";

export {
  type FormattingCommandId,
  formattingCommandIds,
  formattingCommands,
} from "./formatting";

export type MarkdownEditorOptions = {
  /** Accessible name for the editing surface. */
  label: string;
  placeholderText: string;
  /** Called with the full markdown source after every edit. */
  onChange: (source: string) => void;
};

/**
 * Styling hooks for the markdown source. Colors and weights live in `style.css`
 * so they follow the application theme; the syntax characters stay visible.
 */
const markdownHighlighter = tagHighlighter([
  { tag: [tags.heading1, tags.heading2, tags.heading3], class: "md-heading" },
  { tag: [tags.heading4, tags.heading5, tags.heading6], class: "md-heading-minor" },
  { tag: tags.strong, class: "md-strong" },
  { tag: tags.emphasis, class: "md-emphasis" },
  { tag: tags.strikethrough, class: "md-strikethrough" },
  { tag: tags.monospace, class: "md-code" },
  { tag: [tags.link, tags.url], class: "md-link" },
  { tag: tags.quote, class: "md-quote" },
  { tag: tags.processingInstruction, class: "md-mark" },
]);

/**
 * Layout of the editor's own elements, expressed with the application's tokens so it
 * follows light and dark themes. The global :focus-visible rule outlines the content,
 * so the editor's default focus outline is removed.
 */
const markdownEditorTheme = EditorView.theme({
  "&": { minHeight: "172px" },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": { fontFamily: "inherit", lineHeight: "inherit" },
  ".cm-content": { padding: "0", caretColor: "var(--text)" },
  ".cm-line": { padding: "0" },
  ".cm-placeholder": { color: "var(--subtle)" },
});

/**
 * Enter continues the quote or list marker of the current line. On an empty list item
 * it removes the marker and so ends the list. The library default instead inserts a
 * blank line when that item is the second one, which would need two presses.
 */
export const continueMarkupOnEnter: StateCommand = insertNewlineContinueMarkupCommand({
  nonTightLists: false,
});

/**
 * The composer's editing surface: CommonMark plus autolinks and strikethrough.
 *
 * Only keys that edit text are bound here. Application shortcuts, including the
 * formatting commands, are resolved by the shortcut system so they stay rebindable.
 * Tab is deliberately left unbound so it keeps moving focus out of the editor.
 */
export function markdownEditorExtensions(options: MarkdownEditorOptions): Extension[] {
  return [
    history(),
    markdown({
      base: commonmarkLanguage,
      extensions: [Strikethrough, Autolink],
      completeHTMLTags: false,
      addKeymap: false,
    }),
    // Outside quotes and lists these commands decline, so the standard Enter and
    // Backspace bindings below still apply.
    Prec.high(
      keymap.of([
        { key: "Enter", run: continueMarkupOnEnter },
        { key: "Backspace", run: deleteMarkupBackward },
      ]),
    ),
    // None of these keys overlap the formatting shortcuts or Mod+Enter (send).
    keymap.of([...standardKeymap, ...historyKeymap]),
    syntaxHighlighting(markdownHighlighter),
    markdownEditorTheme,
    EditorView.lineWrapping,
    placeholder(options.placeholderText),
    EditorView.contentAttributes.of({
      "aria-label": options.label,
      spellcheck: "true",
      autocapitalize: "sentences",
    }),
    EditorView.updateListener.of((update) => {
      if (update.docChanged) {
        options.onChange(update.state.doc.toString());
      }
    }),
  ];
}
