import type { JSONContent } from "@tiptap/core";
import { webImageUrl } from "./images";

export function literalDocument(body: string): JSONContent {
  return {
    type: "doc",
    content: body.split(/\r\n|\r|\n/).map((line) => ({
      type: "paragraph",
      content: line ? [{ type: "text", text: line }] : [],
    })),
  };
}

export function bodyText(document: JSONContent): string {
  return (document.content ?? []).map(blockText).join("\n");
}

function blockText(node: JSONContent): string {
  const children = node.content ?? [];
  switch (node.type) {
    case "horizontalRule":
      return "---";
    case "image":
      return imageText(node);
    case "table":
      return children
        .map((row) =>
          (row.content ?? []).map((cell) => bodyText(cell).replaceAll("\n", " ")).join(" | "),
        )
        .join("\n");
    case "blockquote":
      return bodyText(node)
        .split("\n")
        .map((line) => (line ? `> ${line}` : ">"))
        .join("\n");
    case "bulletList":
    case "orderedList":
      return children
        .map((item, index) => {
          const start = Number(node.attrs?.start ?? 1);
          const marker = node.type === "orderedList" ? `${start + index}. ` : "- ";
          const [first, ...rest] = bodyText(item).split("\n");
          return [marker + first, ...rest.map((line) => " ".repeat(marker.length) + line)].join(
            "\n",
          );
        })
        .join("\n");
    default:
      return inlineText(children);
  }
}

function imageText(node: JSONContent): string {
  const description = String(node.attrs?.alt ?? "").trim();
  const source = webImageUrl(String(node.attrs?.src ?? ""));
  const label = description ? `[Image: ${description}]` : "[Image]";
  return source ? `${label} <${source}>` : label;
}

function inlineText(nodes: JSONContent[]): string {
  let text = "";
  let linkText = "";
  let href: string | undefined;
  for (const node of nodes) {
    const url: unknown = node.marks?.find((mark) => mark.type === "link")?.attrs?.href;
    const nextHref = typeof url === "string" && /^(https?:|mailto:)/i.test(url) ? url : undefined;
    if (nextHref !== href) {
      text += renderLink(linkText, href);
      linkText = "";
      href = nextHref;
    }
    const value = node.type === "hardBreak" ? "\n" : (node.text ?? "");
    if (href) {
      linkText += value;
    } else {
      text += value;
    }
  }
  return text + renderLink(linkText, href);
}

function renderLink(label: string, href: string | undefined): string {
  return href && label !== href ? `${label} <${href}>` : label;
}
