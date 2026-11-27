import { Button } from "@hotkey/ui";
import type { ChainedCommands, Editor } from "@tiptap/core";
import { EditorContent, useEditor, useEditorState } from "@tiptap/react";
import { useCallback, useRef, useState } from "react";
import { type CommandId, eventStroke, isMac } from "../../lib/shortcuts";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";
import { ComposerBlockMenu } from "./block-menu";
import { belongsToApp } from "./helpers/app-keys";
import { bodyText, literalDocument } from "./helpers/body-text";
import { allowedLink, composerEscape, documentExtensions } from "./helpers/extensions";
import {
  boundedPastedImages,
  embeddedBytesIn,
  imageRefusal,
  imageTypes,
  maxImagesBytes,
  readDataUrl,
} from "./helpers/images";
import { inertHtml } from "./helpers/inert-html";
import { type ImageRequest, type SlashMenuState, slashMenu } from "./helpers/slash-menu";
import { SelectionToolbar } from "./selection-toolbar";
import { TableToolbar } from "./table-toolbar";
import { WebImageForm } from "./web-image-form";

type RichTextEditorProps = {
  initialSource: string;
  initialHtml: string | null;
  disabled: boolean;
  autoFocus: boolean;
  onChange: (body: { body: string; bodyHtmlV1: string }) => void;
  onDismiss: () => void;
  onImageReadPending: (pending: boolean) => void;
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

function focusLinkInput(input: HTMLInputElement | null): void {
  input?.focus();
}

export function RichTextEditor({
  initialSource,
  initialHtml,
  disabled,
  autoFocus,
  onChange,
  onDismiss,
  onImageReadPending,
}: RichTextEditorProps) {
  const dismissRef = useRef(onDismiss);
  dismissRef.current = onDismiss;
  const { register, config } = useShortcuts();
  const [menu, setMenu] = useState<SlashMenuState | null>(null);
  const [editingLink, setEditingLink] = useState(false);
  const [addingWebImage, setAddingWebImage] = useState(false);
  const [imageError, setImageError] = useState("");
  const [tooltipHost, setTooltipHost] = useState<HTMLElement | null>(null);
  const imagePicker = useRef<HTMLInputElement>(null);
  const readingImages = useRef(false);
  const editorRef = useRef<Editor | null>(null);
  const requestImage = (request: ImageRequest) => {
    setImageError("");
    if (request === "web") {
      setAddingWebImage(true);
    } else {
      imagePicker.current?.click();
    }
  };
  const requestRef = useRef(requestImage);
  requestRef.current = requestImage;
  const [extensions] = useState(() => [
    ...documentExtensions,
    composerEscape.configure({ dismiss: () => dismissRef.current() }),
    slashMenu(setMenu, (request) => requestRef.current(request)),
  ]);

  async function insertImages(files: readonly File[], position?: number) {
    const current = editorRef.current;
    if (!current?.isEditable || readingImages.current) {
      return;
    }
    const refusal = imageRefusal(files, embeddedBytesIn(current.state.doc));
    setImageError(refusal ?? "");
    if (refusal) {
      return;
    }
    readingImages.current = true;
    onImageReadPending(true);
    try {
      const images = await Promise.all(
        files.map(async (file) => ({
          type: "image",
          attrs: { src: await readDataUrl(file), alt: file.name },
        })),
      );
      if (current.isDestroyed || !current.isEditable) {
        return;
      }
      const changedBudget = imageRefusal(files, embeddedBytesIn(current.state.doc));
      if (changedBudget) {
        setImageError(changedBudget);
        return;
      }
      const at = Math.min(position ?? current.state.selection.to, current.state.doc.content.size);
      current.chain().focus().insertContentAt(at, images).run();
    } catch {
      setImageError("That image could not be read.");
    } finally {
      readingImages.current = false;
      onImageReadPending(false);
    }
  }

  function takeImageFiles(list: FileList | undefined, position?: number): boolean {
    const files = Array.from(list ?? []).filter((file) => file.type.startsWith("image/"));
    if (files.length === 0) {
      return false;
    }
    void insertImages(files, position);
    return true;
  }

  const editor = useEditor({
    extensions,
    content: initialHtml ?? literalDocument(initialSource),
    parseOptions: { preserveWhitespace: true },
    editable: !disabled,
    autofocus: autoFocus ? "start" : false,
    editorProps: {
      attributes: {
        role: "textbox",
        "aria-label": "Message body",
        "aria-multiline": "true",
        "aria-placeholder": "Write a message, or type / for blocks",
      },
      handleDOMEvents: {
        keydown: (_view, event) => {
          const stroke = eventStroke(event, isMac());
          return stroke !== null && belongsToApp(config, stroke);
        },
      },
      transformPastedHTML: (html, { state }) => {
        const result = boundedPastedImages(html, embeddedBytesIn(state.doc, state.selection));
        if (result.refused) {
          setImageError("Some pasted images exceeded the inline image limit. Attach them instead.");
        }
        return result.html;
      },
      handlePaste: (_view, event) =>
        !event.clipboardData?.getData("text/html") && takeImageFiles(event.clipboardData?.files),
      handleDrop: (view, event, slice, move) => {
        const at = view.posAtCoords({ left: event.clientX, top: event.clientY })?.pos;
        if (takeImageFiles(event.dataTransfer?.files, at)) {
          return true;
        }
        if (
          !move &&
          embeddedBytesIn(view.state.doc) + embeddedBytesIn(slice.content) > maxImagesBytes
        ) {
          setImageError("Images in the message can total up to 3 MB. Attach the rest instead.");
          return true;
        }
        return false;
      },
    },
    onUpdate: ({ editor: current }) =>
      onChange({ body: bodyText(current.getJSON()), bodyHtmlV1: inertHtml(current.state.doc) }),
  });
  editorRef.current = editor;

  const surface = useEditorState({
    editor,
    selector: ({ editor: current }) => ({
      empty: current?.isEmpty ?? true,
      inTable: current?.isActive("table") ?? false,
    }),
  });

  const connectEditor = useCallback(
    (host: HTMLDivElement | null) => {
      if (!host || !editor) {
        return;
      }
      editor.setEditable(!disabled, false);
      setTooltipHost(host.closest<HTMLElement>(".compose-panel"));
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
        data-empty={surface?.empty ?? true}
        editor={editor}
      />
      <span className="sr-only" role="status">
        {menu && !disabled ? (menu.items[menu.active]?.label ?? "No matching blocks") : ""}
      </span>
      {menu && !disabled && <ComposerBlockMenu menu={menu} />}
      {editor && !disabled && (
        <SelectionToolbar
          editor={editor}
          hidden={menu !== null || editingLink}
          tooltipHost={tooltipHost}
          onEditLink={() => setEditingLink(true)}
        />
      )}
      {editor && surface?.inTable && !disabled && (
        <TableToolbar editor={editor} tooltipHost={tooltipHost} />
      )}
      <input
        ref={imagePicker}
        type="file"
        accept={imageTypes.join(",")}
        multiple
        hidden
        tabIndex={-1}
        aria-hidden="true"
        onChange={(event) => {
          takeImageFiles(event.target.files ?? undefined);
          event.target.value = "";
        }}
      />
      {imageError && (
        <p className="compose-error" role="alert">
          {imageError}
        </p>
      )}
      {editor && addingWebImage && !disabled && (
        <WebImageForm
          onInsert={(image) => {
            setAddingWebImage(false);
            editor.chain().focus().insertContent({ type: "image", attrs: image }).run();
          }}
          onCancel={() => {
            setAddingWebImage(false);
            editor.commands.focus();
          }}
        />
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
