import { type ChainedCommands, Extension } from "@tiptap/core";
import Suggestion, { type SuggestionProps } from "@tiptap/suggestion";

export type BlockKind =
  | "text"
  | "heading-1"
  | "heading-2"
  | "heading-3"
  | "bullets"
  | "numbers"
  | "quote"
  | "code"
  | "divider"
  | "table"
  | "image"
  | "web-image";

export type ImageRequest = "file" | "web";

type BlockOption = {
  kind: BlockKind;
  label: string;
  apply: (chain: ChainedCommands) => ChainedCommands;
  request?: ImageRequest;
};

export const textBlocks: readonly BlockOption[] = [
  { kind: "text", label: "Text", apply: (chain) => chain.setParagraph() },
  { kind: "heading-1", label: "Heading 1", apply: (chain) => chain.setHeading({ level: 1 }) },
  { kind: "heading-2", label: "Heading 2", apply: (chain) => chain.setHeading({ level: 2 }) },
  { kind: "heading-3", label: "Heading 3", apply: (chain) => chain.setHeading({ level: 3 }) },
  { kind: "bullets", label: "Bulleted list", apply: (chain) => chain.toggleBulletList() },
  { kind: "numbers", label: "Numbered list", apply: (chain) => chain.toggleOrderedList() },
  { kind: "quote", label: "Quote", apply: (chain) => chain.toggleBlockquote() },
  { kind: "code", label: "Code block", apply: (chain) => chain.toggleCodeBlock() },
];

const blocks: BlockOption[] = [
  ...textBlocks,
  { kind: "divider", label: "Divider", apply: (chain) => chain.setHorizontalRule() },
  {
    kind: "table",
    label: "Table",
    apply: (chain) => chain.insertTable({ rows: 3, cols: 3, withHeaderRow: true }),
  },
  { kind: "image", label: "Image", apply: (chain) => chain, request: "file" },
  { kind: "web-image", label: "Image from link", apply: (chain) => chain, request: "web" },
];

export type SlashMenuState = {
  host: HTMLElement;
  items: readonly BlockOption[];
  active: number;
  choose: (item: BlockOption) => void;
};

export function slashMenuDirection(
  event: Pick<KeyboardEvent, "key" | "ctrlKey" | "altKey" | "metaKey" | "shiftKey">,
): -1 | 0 | 1 {
  if (event.altKey || event.metaKey || event.shiftKey) {
    return 0;
  }
  if (event.ctrlKey) {
    return event.key === "j" ? 1 : event.key === "k" ? -1 : 0;
  }
  return event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
}

export function slashMenu(
  onChange: (menu: SlashMenuState | null) => void,
  onRequest: (request: ImageRequest) => void,
): Extension {
  return Extension.create({
    name: "composerSlashMenu",
    priority: 1100,
    addProseMirrorPlugins() {
      return [
        Suggestion<BlockOption, BlockOption>({
          editor: this.editor,
          char: "/",
          startOfLine: true,
          container: ".compose-dialog",
          offset: { mainAxis: 8 },
          floatingUi: { strategy: "fixed" },
          initialItems: blocks,
          allow: ({ state }) => state.selection.$from.parent.type.name === "paragraph",
          items: ({ query }) =>
            blocks.filter(({ label }) => label.toLowerCase().includes(query.toLowerCase())),
          command: ({ editor, range, props: item }) => {
            item.apply(editor.chain().deleteRange(range)).run();
            if (item.request) {
              onRequest(item.request);
            }
          },
          render: () => {
            let host: HTMLElement | null = null;
            let unmount: (() => void) | undefined;
            let menu: SlashMenuState | null = null;
            let query: string | undefined;
            const update = (props: SuggestionProps<BlockOption, BlockOption>) => {
              if (!host) {
                return;
              }
              const active = query === props.query ? (menu?.active ?? 0) : 0;
              query = props.query;
              menu = { host, items: props.items, active, choose: props.command };
              onChange(menu);
            };
            return {
              onStart: (props) => {
                host = document.createElement("div");
                host.className = "compose-block-anchor";
                unmount = props.mount(host);
                update(props);
              },
              onUpdate: update,
              onExit: () => {
                unmount?.();
                unmount = undefined;
                host = null;
                menu = null;
                query = undefined;
                onChange(null);
              },
              onKeyDown: ({ event, view }) => {
                if (event.isComposing || event.keyCode === 229 || view.composing || !menu) {
                  return false;
                }
                const direction = slashMenuDirection(event);
                const { items, active, choose } = menu;
                if (direction && items.length) {
                  menu = { ...menu, active: (active + direction + items.length) % items.length };
                  onChange(menu);
                  return true;
                }
                if (
                  event.key === "Enter" &&
                  !event.ctrlKey &&
                  !event.metaKey &&
                  !event.altKey &&
                  !event.shiftKey
                ) {
                  const item = items[active];
                  if (item) {
                    choose(item);
                    return true;
                  }
                }
                return false;
              },
            };
          },
        }),
      ];
    },
  });
}
