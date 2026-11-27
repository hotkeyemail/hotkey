import { TooltipProvider } from "@hotkey/ui";
import { CodeIcon } from "@hotkey/ui/icons";
import type { ChainedCommands, Editor } from "@tiptap/core";
import { NodeSelection } from "@tiptap/pm/state";
import { useEditorState } from "@tiptap/react";
import { BubbleMenu } from "@tiptap/react/menus";
import { useState } from "react";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";
import { BlockIcon } from "./block-menu";
import { ComposerIcon, ComposerLinkIcon } from "./composer-icons";
import { backgroundColors, matchesColor, type Swatch, textColors } from "./helpers/palette";
import { textBlocks } from "./helpers/slash-menu";
import { ToolButton } from "./tool-button";

type Panel = "blocks" | "color" | "background";

type SelectionToolbarProps = {
  editor: Editor;
  hidden: boolean;
  tooltipHost: HTMLElement | null;
  onEditLink: () => void;
};

const alignments = [
  { value: "left", label: "Align left", icon: "alignLeft" },
  { value: "center", label: "Align center", icon: "alignCenter" },
  { value: "right", label: "Align right", icon: "alignRight" },
] as const;

export function SelectionToolbar({
  editor,
  hidden,
  tooltipHost,
  onEditLink,
}: SelectionToolbarProps) {
  const { label: shortcutLabel } = useShortcuts();
  const [opened, setOpened] = useState<{ panel: Panel; selection: string } | null>(null);
  const state = useEditorState({
    editor,
    selector: ({ editor: current }) => {
      const style = current.getAttributes("textStyle");
      return {
        selection: `${current.state.selection.from}:${current.state.selection.to}`,
        block: currentBlock(current),
        bold: current.isActive("bold"),
        italic: current.isActive("italic"),
        underline: current.isActive("underline"),
        strike: current.isActive("strike"),
        code: current.isActive("code"),
        link: current.isActive("link"),
        alignment: alignments.find(({ value }) => current.isActive({ textAlign: value }))?.value,
        color: style.color as string | undefined,
        background: style.backgroundColor as string | undefined,
      };
    },
  });
  const panel = opened?.selection === state.selection ? opened.panel : null;
  const toggle = (next: Panel) =>
    setOpened(panel === next ? null : { panel: next, selection: state.selection });
  const run = (apply: (chain: ChainedCommands) => ChainedCommands) =>
    apply(editor.chain().focus()).run();

  const marks = [
    {
      label: "Bold",
      pressed: state.bold,
      glyph: <strong>B</strong>,
      shortcut: shortcutLabel("toggleBold"),
      apply: (chain: ChainedCommands) => chain.toggleBold(),
    },
    {
      label: "Italic",
      pressed: state.italic,
      glyph: <em>I</em>,
      shortcut: shortcutLabel("toggleItalic"),
      apply: (chain: ChainedCommands) => chain.toggleItalic(),
    },
    {
      label: "Underline",
      pressed: state.underline,
      glyph: <u>U</u>,
      shortcut: undefined,
      apply: (chain: ChainedCommands) => chain.toggleUnderline(),
    },
    {
      label: "Strikethrough",
      pressed: state.strike,
      glyph: <s>S</s>,
      shortcut: undefined,
      apply: (chain: ChainedCommands) => chain.toggleStrike(),
    },
    {
      label: "Inline code",
      pressed: state.code,
      glyph: <CodeIcon />,
      shortcut: shortcutLabel("toggleInlineCode"),
      apply: (chain: ChainedCommands) => chain.toggleCode(),
    },
  ];

  return (
    <BubbleMenu
      editor={editor}
      className="compose-format-menu"
      options={{ strategy: "fixed", placement: "top", offset: 10, shift: { padding: 12 } }}
      role="toolbar"
      aria-label="Text formatting"
      onKeyDown={(event) => {
        if (event.key === "Escape") {
          event.preventDefault();
          if (panel) {
            setOpened(null);
          } else {
            editor.chain().focus().setTextSelection(editor.state.selection.to).run();
          }
        }
      }}
      shouldShow={({ editor: current, state: view, element }) =>
        !hidden &&
        !view.selection.empty &&
        !(view.selection instanceof NodeSelection) &&
        (current.isFocused || element.contains(document.activeElement))
      }
    >
      <TooltipProvider delay={250}>
        <ToolButton
          wide
          label="Turn into"
          expanded={panel === "blocks"}
          tooltipHost={tooltipHost}
          onClick={() => toggle("blocks")}
        >
          <BlockIcon kind={state.block.kind} />
          <span className="compose-tool-text">{state.block.label}</span>
          <ComposerIcon name="chevron" />
        </ToolButton>
        <span className="compose-tool-divider" />
        {marks.map(({ label, pressed, glyph, shortcut, apply }) => (
          <ToolButton
            key={label}
            label={label}
            shortcut={shortcut}
            pressed={pressed}
            tooltipHost={tooltipHost}
            onClick={() => run(apply)}
          >
            {glyph}
          </ToolButton>
        ))}
        <ToolButton
          label="Link"
          shortcut={shortcutLabel("insertLink")}
          pressed={state.link}
          tooltipHost={tooltipHost}
          onClick={onEditLink}
        >
          <ComposerLinkIcon />
        </ToolButton>
        <span className="compose-tool-divider" />
        <ToolButton
          label="Text color"
          expanded={panel === "color"}
          tooltipHost={tooltipHost}
          onClick={() => toggle("color")}
        >
          <span className="compose-tool-color">
            <ComposerIcon name="textColor" />
            <span
              className="compose-tool-color-bar"
              style={{ background: state.color ?? "currentColor" }}
            />
          </span>
        </ToolButton>
        <ToolButton
          label="Background color"
          expanded={panel === "background"}
          tooltipHost={tooltipHost}
          onClick={() => toggle("background")}
        >
          <span className="compose-tool-color">
            <ComposerIcon name="fill" />
            <span
              className="compose-tool-color-bar"
              style={{ background: state.background ?? "var(--line)" }}
            />
          </span>
        </ToolButton>
        <span className="compose-tool-divider" />
        {alignments.map(({ value, label, icon }) => (
          <ToolButton
            key={value}
            label={label}
            pressed={state.alignment === value}
            tooltipHost={tooltipHost}
            onClick={() => run((chain) => chain.setTextAlign(value))}
          >
            <ComposerIcon name={icon} />
          </ToolButton>
        ))}
        <span className="compose-tool-divider" />
        <ToolButton
          label="Clear formatting"
          tooltipHost={tooltipHost}
          onClick={() => run((chain) => chain.unsetAllMarks().unsetTextAlign())}
        >
          <ComposerIcon name="clear" />
        </ToolButton>
      </TooltipProvider>
      {panel === "blocks" && (
        <div className="compose-tool-panel compose-tool-blocks">
          {textBlocks.map((item) => (
            <button
              key={item.kind}
              type="button"
              aria-pressed={state.block.kind === item.kind}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => {
                setOpened(null);
                run(item.apply);
              }}
            >
              <BlockIcon kind={item.kind} />
              {item.label}
            </button>
          ))}
        </div>
      )}
      {panel === "color" && (
        <Swatches
          title="Text color"
          swatches={textColors}
          current={state.color}
          kind="text"
          onChoose={(value) => {
            setOpened(null);
            run((chain) => (value ? chain.setColor(value) : chain.unsetColor()));
          }}
        />
      )}
      {panel === "background" && (
        <Swatches
          title="Background color"
          swatches={backgroundColors}
          current={state.background}
          kind="background"
          onChoose={(value) => {
            setOpened(null);
            run((chain) =>
              value ? chain.setBackgroundColor(value) : chain.unsetBackgroundColor(),
            );
          }}
        />
      )}
    </BubbleMenu>
  );
}

function currentBlock(editor: Editor) {
  const [text, heading1, heading2, heading3, bullets, numbers, quote, code] = textBlocks;
  const active = [
    [editor.isActive("bulletList"), bullets],
    [editor.isActive("orderedList"), numbers],
    [editor.isActive("blockquote"), quote],
    [editor.isActive("codeBlock"), code],
    [editor.isActive("heading", { level: 1 }), heading1],
    [editor.isActive("heading", { level: 2 }), heading2],
    [editor.isActive("heading", { level: 3 }), heading3],
  ] as const;
  const found = active.find(([isActive]) => isActive)?.[1] ?? text;
  if (!found) {
    throw new Error("The composer has no text block");
  }
  return { kind: found.kind, label: found.label };
}

type SwatchesProps = {
  title: string;
  swatches: readonly Swatch[];
  current: string | undefined;
  kind: "text" | "background";
  onChoose: (value: string | null) => void;
};

function Swatches({ title, swatches, current, kind, onChoose }: SwatchesProps) {
  return (
    <fieldset className="compose-tool-panel compose-swatches">
      <legend className="sr-only">{title}</legend>
      <span className="compose-swatches-title" aria-hidden="true">
        {title}
      </span>
      {[{ label: "Default", value: null }, ...swatches].map(({ label, value }) => (
        <button
          key={label}
          type="button"
          aria-pressed={value ? matchesColor(current, { label, value }) : !current}
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => onChoose(value)}
        >
          <span
            className="compose-swatch"
            aria-hidden="true"
            style={
              kind === "text"
                ? { color: value ?? undefined }
                : { background: value ?? undefined, color: value ? "#171717" : undefined }
            }
          >
            A
          </span>
          {label}
        </button>
      ))}
    </fieldset>
  );
}
