import { type ChainedCommands, Extension } from "@tiptap/core";
import { EditorContent, useEditor } from "@tiptap/react";
import { BubbleMenu } from "@tiptap/react/menus";
import StarterKit from "@tiptap/starter-kit";
import { useCallback, useState } from "react";
import type { CommandId } from "../../lib/shortcuts/core";
import { useShortcuts } from "../shortcuts/provider";
import { bodyText, literalDocument } from "./helpers/body-text";
import { type SlashMenuState, slashMenu } from "./helpers/slash-menu";

type RichTextEditorProps = {
  initialSource: string;
  initialHtml: string | null;
  disabled: boolean;
  onChange: (body: { body: string; bodyHtmlV1: string }) => void;
};

const formatCommands = {
  toggleBold: (chain) => chain.toggleBold(),
  toggleItalic: (chain) => chain.toggleItalic(),
  toggleInlineCode: (chain) => chain.toggleCode(),
  toggleBulletedList: (chain) => chain.toggleBulletList(),
  toggleNumberedList: (chain) => chain.toggleOrderedList(),
  toggleQuote: (chain) => chain.toggleBlockquote(),
  indentListItem: (chain) => chain.sinkListItem("listItem"),
  outdentListItem: (chain) => chain.liftListItem("listItem"),
} satisfies Partial<Record<CommandId, (chain: ChainedCommands) => ChainedCommands>>;

const inlineActions: Array<{ label: string; apply: (chain: ChainedCommands) => ChainedCommands }> =
  [
    { label: "Bold", apply: formatCommands.toggleBold },
    { label: "Italic", apply: formatCommands.toggleItalic },
    { label: "Strike", apply: (chain) => chain.toggleStrike() },
    { label: "Code", apply: formatCommands.toggleInlineCode },
  ];

const restoreMarkdownInput = Extension.create({
  name: "restoreMarkdownInput",
  priority: 1050,
  addKeyboardShortcuts() {
    return { "Mod-z": () => this.editor.commands.undoInputRule() };
  },
});

function focusLinkInput(input: HTMLInputElement | null): void {
  input?.focus();
}

const hotkeyFormatting = new Set([
  "bold",
  "italic",
  "code",
  "strike",
  "bulletList",
  "orderedList",
  "blockquote",
]);

const composerKit = StarterKit.extend({
  addExtensions() {
    return (this.parent?.() ?? []).map((extension) =>
      hotkeyFormatting.has(extension.name)
        ? extension.extend({ addKeyboardShortcuts: () => ({}) })
        : extension,
    );
  },
}).configure({
  heading: { levels: [1, 2, 3] },
  codeBlock: false,
  horizontalRule: false,
  underline: false,
  link: { openOnClick: false, isAllowedUri: (url) => allowedLink(url) },
});

function allowedLink(value: string): boolean {
  return URL.canParse(value) && ["https:", "http:", "mailto:"].includes(new URL(value).protocol);
}

export function RichTextEditor({
  initialSource,
  initialHtml,
  disabled,
  onChange,
}: RichTextEditorProps) {
  const { register } = useShortcuts();
  const [menu, setMenu] = useState<SlashMenuState | null>(null);
  const [editingLink, setEditingLink] = useState(false);
  const [extensions] = useState(() => [composerKit, restoreMarkdownInput, slashMenu(setMenu)]);
  const editor = useEditor({
    extensions,
    content: initialHtml ?? literalDocument(initialSource),
    parseOptions: { preserveWhitespace: true },
    editable: !disabled,
    editorProps: {
      attributes: { role: "textbox", "aria-label": "Message body", "aria-multiline": "true" },
    },
    onUpdate: ({ editor: current }) =>
      onChange({ body: bodyText(current.getJSON()), bodyHtmlV1: current.getHTML() }),
  });

  const connectEditor = useCallback(
    (host: HTMLDivElement | null) => {
      if (!host || !editor) {
        return;
      }
      editor.setEditable(!disabled, false);
      const unregister = Object.entries(formatCommands).map(([id, apply]) =>
        register(id as keyof typeof formatCommands, {
          run: () => {
            if (editor.isEditable) {
              apply(editor.chain().focus()).run();
            }
          },
        }),
      );
      unregister.push(
        register("insertLink", {
          run: () => {
            if (editor.isEditable) {
              setEditingLink(true);
            }
          },
        }),
      );
      return () => {
        for (const remove of unregister) {
          remove();
        }
      };
    },
    [disabled, editor, register],
  );

  return (
    <div className="compose-rich-editor" ref={connectEditor}>
      <EditorContent className="compose-editor" editor={editor} />
      <span className="sr-only" role="status">
        {menu && !disabled ? (menu.items[menu.active]?.label ?? "No matching blocks") : ""}
      </span>
      {menu && !disabled && (
        <div className="compose-block-menu" role="listbox" aria-label="Insert block">
          {menu.items.length === 0 && <p>No matching blocks</p>}
          {menu.items.map((item, index) => (
            <button
              key={item.label}
              type="button"
              tabIndex={-1}
              role="option"
              aria-selected={index === menu.active}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => menu.choose(item)}
            >
              {item.label}
            </button>
          ))}
        </div>
      )}
      {editor && !disabled && (
        <BubbleMenu
          editor={editor}
          className="compose-format-menu"
          shouldShow={({ editor: current, state, element }) =>
            !menu &&
            !editingLink &&
            !state.selection.empty &&
            (current.isFocused || element.contains(document.activeElement))
          }
        >
          {inlineActions.map(({ label, apply }) => (
            <button
              key={label}
              type="button"
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => apply(editor.chain().focus()).run()}
            >
              {label}
            </button>
          ))}
          <button
            type="button"
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => setEditingLink(true)}
          >
            Link
          </button>
        </BubbleMenu>
      )}
      {editor && editingLink && !disabled && (
        <form
          className="compose-link-form"
          onSubmit={(event) => {
            event.preventDefault();
            const href = String(new FormData(event.currentTarget).get("url") ?? "").trim();
            if (href && !allowedLink(href)) {
              const input = event.currentTarget.elements.namedItem("url");
              if (input instanceof HTMLInputElement) {
                input.setCustomValidity("Enter an HTTP, HTTPS, or mailto link.");
                input.reportValidity();
              }
              return;
            }
            const chain = editor.chain().focus().extendMarkRange("link");
            if (href) {
              chain.setLink({ href }).run();
            } else {
              chain.unsetLink().run();
            }
            setEditingLink(false);
          }}
        >
          <label>
            Link URL
            <input
              name="url"
              defaultValue={editor.getAttributes("link").href ?? ""}
              ref={focusLinkInput}
              onInput={(event) => event.currentTarget.setCustomValidity("")}
            />
          </label>
          <button type="submit">Apply</button>
          <button
            type="button"
            onClick={() => {
              setEditingLink(false);
              editor.commands.focus();
            }}
          >
            Cancel
          </button>
        </form>
      )}
    </div>
  );
}
