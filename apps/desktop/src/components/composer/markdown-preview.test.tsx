import { describe, expect, test } from "bun:test";
import { renderToStaticMarkup } from "react-dom/server";
import { MarkdownPreview, parseMarkdown } from "./markdown-preview";

function render(source: string): string {
  return renderToStaticMarkup(<MarkdownPreview source={source} />);
}

describe("markdown preview", () => {
  test("renders the compose dialect without leaving markup in the formatted result", () => {
    const output = render("# Update\n\nHello **team** and _friends_.\n\n- First\n- Second");

    expect(output).toContain("<h1>Update</h1>");
    expect(output).toContain("Hello <strong>team</strong> and <em>friends</em>.");
    expect(output).toContain("<ul><li><p>First</p></li><li><p>Second</p></li></ul>");
    expect(output).not.toContain("**team**");
  });

  test("opens only safe links and leaves raw HTML as text", () => {
    const output = render("[Docs](https://hotkey.test) [Unsafe](javascript:alert(1)) <b>text</b>");

    expect(output).toContain('href="https://hotkey.test"');
    expect(output).not.toContain("javascript:");
    expect(output).toContain("&lt;b&gt;text&lt;/b&gt;");
  });

  test("keeps images outside the dialect visible as source", () => {
    expect(render("![alt text](https://hotkey.test/image.png)")).toContain(
      "![alt text](https://hotkey.test/image.png)",
    );
  });

  test("uses the same extensions as the editor for strikethrough and autolinks", () => {
    const document = parseMarkdown("~~removed~~ <https://hotkey.test>");

    expect(document.children[0]?.children.map((node) => node.type)).toEqual([
      "Strikethrough",
      "Autolink",
    ]);
  });
});
