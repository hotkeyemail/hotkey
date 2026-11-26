import { DOMSerializer, type Node } from "@tiptap/pm/model";

export function inertHtml(body: Node): string {
  const inert = document.implementation.createHTMLDocument();
  const container = inert.createElement("div");
  DOMSerializer.fromSchema(body.type.schema).serializeFragment(
    body.content,
    { document: inert },
    container,
  );
  return container.innerHTML;
}
