import { Kbd } from "@hotkey/ui";
import { ArrowUpRightIcon } from "@hotkey/ui/icons";
import { createPortal } from "react-dom";
import { ComposerIcon } from "./composer-icons";
import type { BlockKind, SlashMenuState } from "./helpers/slash-menu";

function revealOption(option: HTMLButtonElement | null): void {
  option?.scrollIntoView({ block: "nearest" });
}

export function ComposerBlockMenu({ menu }: { menu: SlashMenuState }) {
  return createPortal(
    <div className="compose-block-menu">
      <div className="compose-block-options" role="listbox" aria-label="Insert block">
        {menu.items.length === 0 && <p>No matching blocks</p>}
        {menu.items.map((item, index) => (
          <button
            key={item.kind}
            ref={index === menu.active ? revealOption : undefined}
            type="button"
            tabIndex={-1}
            role="option"
            aria-selected={index === menu.active}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => menu.choose(item)}
          >
            <BlockIcon kind={item.kind} />
            <span>{item.label}</span>
            {index === menu.active && <ArrowUpRightIcon className="compose-block-apply" />}
          </button>
        ))}
      </div>
      <div className="compose-menu-keys" aria-hidden="true">
        <span>
          <Kbd>↑</Kbd>
          <Kbd>↓</Kbd> <Kbd>Ctrl J/K</Kbd>
        </span>
        <span>
          <Kbd>↵</Kbd> Apply
        </span>
      </div>
    </div>,
    menu.host,
  );
}

export function BlockIcon({ kind }: { kind: BlockKind }) {
  if (kind === "code") {
    return <ComposerIcon name="codeBlock" />;
  }
  if (kind === "divider") {
    return <ComposerIcon name="divider" />;
  }
  if (kind === "table") {
    return <ComposerIcon name="table" />;
  }
  if (kind === "image") {
    return <ComposerIcon name="image" />;
  }
  if (kind === "web-image") {
    return <ComposerIcon name="webImage" />;
  }
  if (kind === "text" || kind.startsWith("heading")) {
    return (
      <span className="compose-block-glyph" aria-hidden="true">
        {kind === "text" ? "T" : `H${kind.slice(-1)}`}
      </span>
    );
  }
  return (
    <svg
      width="16"
      height="16"
      viewBox="0 0 16 16"
      aria-hidden="true"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.35"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {kind === "quote" ? (
        <path d="M6.5 5H3v5h3V7.5H3M13 5H9.5v5h3V7.5h-3" />
      ) : (
        <>
          <path d="M6 4h7M6 8h7m-7 4h7" />
          {kind === "bullets" ? (
            <path d="M3 4h.01M3 8h.01M3 12h.01" />
          ) : (
            <path d="m2.5 4 1-1v2m-1 2.5h1l-1 1.5h1m-1 2h1v2h-1m.5-1h.5" />
          )}
        </>
      )}
    </svg>
  );
}
