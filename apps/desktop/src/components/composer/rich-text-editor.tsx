import { Button } from "@hotkey/ui";
import { CodeIcon } from "@hotkey/ui/icons";
import { type ChainedCommands, Extension } from "@tiptap/core";
import { EditorContent, useEditor, useEditorState } from "@tiptap/react";
import { BubbleMenu } from "@tiptap/react/menus";
import StarterKit from "@tiptap/starter-kit";
import { useCallback, useRef, useState } from "react";
import type { CommandId } from "../../lib/shortcuts/core";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";
import { ComposerBlockMenu } from "./block-menu";
import { ComposerLinkIcon } from "./composer-icons";
import { bodyText, literalDocument } from "./helpers/body-text";
import { type SlashMenuState, slashMenu } from "./helpers/slash-menu";

type RichTextEditorProps = {
  initialSource: string;
  initialHtml: string | null;
  disabled: boolean;
  onChange: (body: { body: string; bodyHtmlV1: string }) => void;
  onDismiss: () => void;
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

const inlineActions = [
  {
    label: "Bold",
    mark: "bold",
    glyph: <strong>B</strong>,
    command: "toggleBold",
    apply: formatCommands.toggleBold,
  },
  {
    label: "Italic",
    mark: "italic",
    glyph: <em>I</em>,
    command: "toggleItalic",
    apply: formatCommands.toggleItalic,
  },
  {
    label: "Strikethrough",
    mark: "strike",
    glyph: <s>S</s>,
    command: null,
    apply: (chain: ChainedCommands) => chain.toggleStrike(),
  },
  {
    label: "Inline code",
    mark: "code",
    glyph: <CodeIcon />,
    command: "toggleInlineCode",
    apply: formatCommands.toggleInlineCode,
  },
] as const;

const composerEscape = Extension.create<{ dismiss: () => void }>({
  name: "composerEscape",
  addOptions: () => ({ dismiss: () => {} }),
  addKeyboardShortcuts() {
    return {
      Escape: () => {
        const { empty, to } = this.editor.state.selection;
        if (empty) {
          this.options.dismiss();
          return true;
        }
        return this.editor.commands.setTextSelection(to);
      },
    };
  },
});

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
  onDismiss,
}: RichTextEditorProps) {
  const dismissRef = useRef(onDismiss);
  dismissRef.current = onDismiss;
  const { register, label: shortcutLabel } = useShortcuts();
  const [menu, setMenu] = useState<SlashMenuState | null>(null);
  const [editingLink, setEditingLink] = useState(false);
  const [extensions] = useState(() => [
    composerKit,
    restoreMarkdownInput,
    composerEscape.configure({ dismiss: () => dismissRef.current() }),
    slashMenu(setMenu),
  ]);
  const editor = useEditor({
    extensions,
    content: initialHtml ?? literalDocument(initialSource),
    parseOptions: { preserveWhitespace: true },
    editable: !disabled,
    editorProps: {
      attributes: {
        role: "textbox",
        "aria-label": "Message body",
        "aria-multiline": "true",
        "aria-placeholder": "Write a message, or type / for blocks",
      },
    },
    onUpdate: ({ editor: current }) =>
      onChange({ body: bodyText(current.getJSON()), bodyHtmlV1: current.getHTML() }),
  });

  const activeMarks = useEditorState({
    editor,
    selector: ({ editor: current }) => ({
      bold: current?.isActive("bold") ?? false,
      italic: current?.isActive("italic") ?? false,
      strike: current?.isActive("strike") ?? false,
      code: current?.isActive("code") ?? false,
      link: current?.isActive("link") ?? false,
      empty: current?.isEmpty ?? true,
    }),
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
      <EditorContent
        className="compose-editor"
        data-empty={activeMarks?.empty ?? true}
        editor={editor}
      />
      <span className="sr-only" role="status">
        {menu && !disabled ? (menu.items[menu.active]?.label ?? "No matching blocks") : ""}
      </span>
      {menu && !disabled && <ComposerBlockMenu menu={menu} />}
      {editor && !disabled && (
        <BubbleMenu
          editor={editor}
          className="compose-format-menu"
          options={{ placement: "top", offset: 8 }}
          role="group"
          aria-label="Text formatting"
          onKeyDown={(event) => {
            if (event.key === "Escape") {
              event.preventDefault();
              editor.chain().focus().setTextSelection(editor.state.selection.to).run();
            }
          }}
          shouldShow={({ editor: current, state, element }) =>
            !menu &&
            !editingLink &&
            !state.selection.empty &&
            (current.isFocused || element.contains(document.activeElement))
          }
        >
          {inlineActions.map(({ label, mark, glyph, command, apply }) => {
            const binding = command && shortcutLabel(command);
            return (
              <Button
                key={mark}
                variant="ghost"
                size="icon-sm"
                aria-label={label}
                aria-pressed={activeMarks?.[mark] ?? false}
                title={binding ? `${label} (${binding})` : label}
                onMouseDown={(event) => event.preventDefault()}
                onClick={() => apply(editor.chain().focus()).run()}
              >
                {glyph}
              </Button>
            );
          })}
          <Button
            variant="ghost"
            size="icon-sm"
            className="compose-format-link"
            aria-label="Edit link"
            aria-pressed={activeMarks?.link ?? false}
            title={shortcutLabel("insertLink") || "Edit link"}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => setEditingLink(true)}
          >
            <ComposerLinkIcon />
          </Button>
        </BubbleMenu>
      )}
      {editor && editingLink && !disabled && (
        <form
          className="compose-link-form"
          onKeyDown={(event) => {
            if (event.key === "Escape" && !event.nativeEvent.isComposing) {
              event.preventDefault();
              setEditingLink(false);
              editor.commands.focus();
            }
          }}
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
          <Button size="sm" type="submit">
            Apply
          </Button>
          <Button
            variant="ghost"
            size="sm"
            type="button"
            onClick={() => {
              setEditingLink(false);
              editor.commands.focus();
            }}
          >
            Cancel
          </Button>
        </form>
      )}
    </div>
  );
}
