import { TooltipProvider } from "@hotkey/ui";
import type { ChainedCommands, Editor } from "@tiptap/core";
import { type ComposerGlyph, ComposerIcon } from "./composer-icons";
import { ToolButton } from "./tool-button";

type TableAction = {
  label: string;
  icon: ComposerGlyph;
  apply: (chain: ChainedCommands) => ChainedCommands;
};

const groups: readonly (readonly TableAction[])[] = [
  [
    { label: "Insert row above", icon: "rowAbove", apply: (chain) => chain.addRowBefore() },
    { label: "Insert row below", icon: "rowBelow", apply: (chain) => chain.addRowAfter() },
    {
      label: "Insert column left",
      icon: "columnLeft",
      apply: (chain) => chain.addColumnBefore(),
    },
    {
      label: "Insert column right",
      icon: "columnRight",
      apply: (chain) => chain.addColumnAfter(),
    },
  ],
  [
    { label: "Delete row", icon: "deleteRow", apply: (chain) => chain.deleteRow() },
    { label: "Delete column", icon: "deleteColumn", apply: (chain) => chain.deleteColumn() },
  ],
  [
    { label: "Toggle header row", icon: "headerRow", apply: (chain) => chain.toggleHeaderRow() },
    { label: "Delete table", icon: "deleteTable", apply: (chain) => chain.deleteTable() },
  ],
];

export function TableToolbar({
  editor,
  tooltipHost,
}: {
  editor: Editor;
  tooltipHost: HTMLElement | null;
}) {
  return (
    <div className="compose-context-bar" role="toolbar" aria-label="Table">
      <span className="compose-context-title">
        <ComposerIcon name="table" /> Table
      </span>
      <TooltipProvider delay={250}>
        {groups.map((group) => (
          <div className="compose-context-group" key={group[0]?.label}>
            {group.map(({ label, icon, apply }) => (
              <ToolButton
                key={label}
                label={label}
                tooltipHost={tooltipHost}
                onClick={() => apply(editor.chain().focus()).run()}
              >
                <ComposerIcon name={icon} />
              </ToolButton>
            ))}
          </div>
        ))}
      </TooltipProvider>
    </div>
  );
}
