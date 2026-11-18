import { Autolink, parser, Strikethrough } from "@lezer/markdown";
import { createElement, type ReactNode, useDeferredValue, useId, useMemo } from "react";

export type MarkdownNode = {
  type: string;
  from: number;
  to: number;
  children: MarkdownNode[];
};

type MarkdownTreeCursor = {
  name: string;
  from: number;
  to: number;
  firstChild(): boolean;
  nextSibling(): boolean;
  parent(): boolean;
};

const markdownParser = parser.configure([Strikethrough, Autolink]);
const markupNodes = new Set([
  "CodeMark",
  "EmphasisMark",
  "HeaderMark",
  "LinkMark",
  "ListMark",
  "QuoteMark",
]);

/**
 * A safe, read-only rendering of the compose dialect. It creates React elements
 * from the parser tree instead of turning user-authored Markdown into HTML.
 */
export function MarkdownPreview({ source }: { source: string }) {
  // Keeping preview parsing out of the editor's urgent update path protects typing
  // when a user pastes a large session-only draft.
  const deferredSource = useDeferredValue(source);
  const previewSource = source.length === 0 ? source : deferredSource;
  const document = useMemo(() => parseMarkdown(previewSource), [previewSource]);
  const titleId = useId();

  return (
    <section className="compose-preview" aria-labelledby={titleId}>
      <h2 id={titleId} className="compose-preview-label">
        Preview
      </h2>
      <div className="compose-preview-content select-text">
        {previewSource.length === 0 ? (
          <p className="compose-preview-placeholder">Formatted text appears here as you type.</p>
        ) : (
          renderDocument(previewSource, document)
        )}
      </div>
    </section>
  );
}

/** Exposed for focused tests of the same parser configuration used by the preview. */
export function parseMarkdown(source: string): MarkdownNode {
  return readNode(markdownParser.parse(source).cursor());
}

function readNode(cursor: MarkdownTreeCursor): MarkdownNode {
  const children: MarkdownNode[] = [];
  if (cursor.firstChild()) {
    do {
      children.push(readNode(cursor));
    } while (cursor.nextSibling());
    cursor.parent();
  }
  return { type: cursor.name, from: cursor.from, to: cursor.to, children };
}

function renderDocument(source: string, document: MarkdownNode): ReactNode {
  return document.children.map((node) => renderBlock(source, node));
}

function renderBlock(source: string, node: MarkdownNode): ReactNode {
  const key = nodeKey(node);
  const headingLevel = headingLevelFor(node.type);
  if (headingLevel) {
    const content = renderInline(source, node);
    const first = content[0];
    const lastIndex = content.length - 1;
    if (typeof first === "string") {
      content[0] = first.trimStart();
    }
    const last = content[lastIndex];
    if (typeof last === "string") {
      content[lastIndex] = last.trimEnd();
    }
    return createElement(`h${headingLevel}`, { key }, content);
  }
  switch (node.type) {
    case "Paragraph":
      return <p key={key}>{renderInline(source, node)}</p>;
    case "Blockquote":
      return <blockquote key={key}>{renderBlocks(source, node.children)}</blockquote>;
    case "BulletList":
      return <ul key={key}>{renderListItems(source, node.children)}</ul>;
    case "OrderedList":
      return <ol key={key}>{renderListItems(source, node.children)}</ol>;
    case "FencedCode":
    case "CodeBlock":
      return (
        <pre key={key}>
          <code>{codeText(source, node)}</code>
        </pre>
      );
    case "HorizontalRule":
      return <hr key={key} />;
    default:
      // Unsupported block syntax remains readable rather than disappearing.
      return <p key={key}>{renderInline(source, node)}</p>;
  }
}

function renderBlocks(source: string, nodes: MarkdownNode[]): ReactNode {
  return nodes
    .filter((node) => !markupNodes.has(node.type))
    .map((node) => renderBlock(source, node));
}

function renderListItems(source: string, nodes: MarkdownNode[]): ReactNode {
  return nodes
    .filter((node) => node.type === "ListItem")
    .map((node) => <li key={nodeKey(node)}>{renderBlocks(source, node.children)}</li>);
}

function renderInline(source: string, node: MarkdownNode): ReactNode[] {
  return renderRange(source, node.from, node.to, node.children);
}

function renderRange(
  source: string,
  from: number,
  to: number,
  children: MarkdownNode[],
  omittedNodeTypes: ReadonlySet<string> = new Set(),
): ReactNode[] {
  const content: ReactNode[] = [];
  let position = from;
  for (const child of children) {
    if (position < child.from) {
      content.push(source.slice(position, child.from));
    }
    const renderedChild = omittedNodeTypes.has(child.type) ? null : renderInlineNode(source, child);
    if (renderedChild !== null) {
      content.push(renderedChild);
    }
    position = child.to;
  }
  if (position < to) {
    content.push(source.slice(position, to));
  }
  return content;
}

function renderInlineNode(source: string, node: MarkdownNode): ReactNode | null {
  const key = nodeKey(node);
  if (markupNodes.has(node.type)) {
    return null;
  }
  switch (node.type) {
    case "StrongEmphasis":
      return <strong key={key}>{renderInline(source, node)}</strong>;
    case "Emphasis":
      return <em key={key}>{renderInline(source, node)}</em>;
    case "Strikethrough":
      return <s key={key}>{renderInline(source, node)}</s>;
    case "InlineCode":
      return <code key={key}>{renderInline(source, node)}</code>;
    case "Link":
    case "Autolink":
      return renderLink(source, node);
    case "Image":
      // Images are outside the compose dialect, so leave their source visible.
      return source.slice(node.from, node.to);
    case "Escape":
      return source.slice(node.from + 1, node.to);
    case "Entity":
      return decodeEntity(source.slice(node.from, node.to));
    default:
      return renderRange(source, node.from, node.to, node.children);
  }
}

function renderLink(source: string, node: MarkdownNode): ReactNode {
  const url = node.children.find((child) => child.type === "URL");
  const href = url ? safeHref(source.slice(url.from, url.to)) : null;
  const label = renderRange(source, node.from, node.to, node.children, new Set(["URL"]));
  if (!href) {
    return <span key={nodeKey(node)}>{label}</span>;
  }
  return (
    <a key={nodeKey(node)} href={href} rel="noreferrer" target="_blank">
      {label}
    </a>
  );
}

function safeHref(value: string): string | null {
  try {
    const url = new URL(value);
    return ["http:", "https:", "mailto:"].includes(url.protocol) ? value : null;
  } catch {
    return null;
  }
}

function codeText(source: string, node: MarkdownNode): string {
  return node.children
    .filter((child) => child.type === "CodeText")
    .map((child) => source.slice(child.from, child.to))
    .join("");
}

function headingLevelFor(type: string): number | null {
  const match = /Heading([1-6])$/.exec(type);
  return match ? Number(match[1]) : null;
}

function nodeKey(node: MarkdownNode): string {
  return `${node.type}-${node.from}-${node.to}`;
}

function decodeEntity(value: string): string {
  const namedEntities: Record<string, string> = {
    "&amp;": "&",
    "&apos;": "'",
    "&gt;": ">",
    "&lt;": "<",
    "&quot;": '"',
  };
  const namedValue = namedEntities[value];
  if (namedValue) {
    return namedValue;
  }
  const numericEntity = /^&#(x[\da-f]+|\d+);$/i.exec(value)?.[1];
  if (!numericEntity) {
    return value;
  }
  const radix = numericEntity.startsWith("x") || numericEntity.startsWith("X") ? 16 : 10;
  const codePoint = Number.parseInt(numericEntity.replace(/^x/i, ""), radix);
  return codePoint >= 0 && codePoint <= 0x10ffff ? String.fromCodePoint(codePoint) : value;
}
