import { Extension } from "@tiptap/core";
import Image from "@tiptap/extension-image";
import { TableKit } from "@tiptap/extension-table";
import TextAlign from "@tiptap/extension-text-align";
import { BackgroundColor, Color, TextStyle } from "@tiptap/extension-text-style";
import StarterKit from "@tiptap/starter-kit";
import { isEmbeddedImage, webImageUrl } from "./images";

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
    return (this.parent?.() ?? []).map((extension) => {
      if (extension.name === "codeBlock") {
        return extension.extend({
          addKeyboardShortcuts() {
            const { "Mod-Alt-c": _, ...editing } = this.parent?.() ?? {};
            return editing;
          },
        });
      }
      return hotkeyFormatting.has(extension.name)
        ? extension.extend({ addKeyboardShortcuts: () => ({}) })
        : extension;
    });
  },
}).configure({
  heading: { levels: [1, 2, 3] },
  link: { openOnClick: false, isAllowedUri: (url) => allowedLink(url) },
});

export function allowedLink(value: string): boolean {
  return URL.canParse(value) && ["https:", "http:", "mailto:"].includes(new URL(value).protocol);
}

const ComposerImage = Image.extend({
  addAttributes() {
    return { src: { default: null }, alt: { default: null } };
  },
  parseHTML() {
    return [
      {
        tag: "img[src]",
        getAttrs: (element) => {
          const source = element.getAttribute("src") ?? "";
          return isEmbeddedImage(source) || webImageUrl(source) ? null : false;
        },
      },
    ];
  },
  addInputRules: () => [],
  addNodeView() {
    return ({ node }) => {
      const source = String(node.attrs.src);
      const description = String(node.attrs.alt ?? "");
      const dom = document.createElement("figure");
      dom.className = "compose-image";
      if (isEmbeddedImage(source)) {
        const image = document.createElement("img");
        image.src = source;
        image.alt = description;
        dom.append(image);
      } else {
        dom.classList.add("compose-web-image");
        const title = document.createElement("strong");
        title.textContent = description || "Web image";
        const detail = document.createElement("span");
        detail.textContent = `Not loaded here. Recipients load it from ${source}`;
        dom.append(title, detail);
      }
      return { dom };
    };
  },
});

const ComposerTextAlign = TextAlign.extend({ addKeyboardShortcuts: () => ({}) });

export const composerEscape = Extension.create<{ dismiss: () => void }>({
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

export const documentExtensions = [
  composerKit,
  restoreMarkdownInput,
  TextStyle,
  Color,
  BackgroundColor,
  ComposerTextAlign.configure({ types: ["heading", "paragraph"] }),
  TableKit.configure({ table: { resizable: false } }),
  ComposerImage.configure({ allowBase64: true }),
];
