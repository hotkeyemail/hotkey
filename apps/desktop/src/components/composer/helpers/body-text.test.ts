import { describe, expect, test } from "bun:test";
import { bodyText, literalDocument } from "./body-text";

test("keeps literal Markdown characters and blank lines", () => {
  const text = "#123 is fixed\n\n> 10 minutes\n";
  expect(bodyText(literalDocument(text))).toBe(text);
});

test("keeps list numbers and quote boundaries readable", () => {
  expect(
    bodyText({
      type: "doc",
      content: [
        {
          type: "orderedList",
          attrs: { start: 3 },
          content: [
            {
              type: "listItem",
              content: [
                {
                  type: "blockquote",
                  content: [
                    {
                      type: "paragraph",
                      content: [
                        { type: "text", text: "First line" },
                        { type: "hardBreak" },
                        { type: "text", text: "Second line" },
                      ],
                    },
                  ],
                },
              ],
            },
          ],
        },
      ],
    }),
  ).toBe("3. > First line\n   > Second line");
});

test("includes the destination once when a link spans differently formatted text", () => {
  const link = { type: "link", attrs: { href: "https://example.test/plan" } };
  expect(
    bodyText({
      type: "doc",
      content: [
        {
          type: "paragraph",
          content: [
            { type: "text", text: "Read the " },
            { type: "text", text: "revised ", marks: [link, { type: "bold" }] },
            { type: "text", text: "plan", marks: [link] },
            { type: "text", text: "." },
          ],
        },
      ],
    }),
  ).toBe("Read the revised plan <https://example.test/plan>.");
});

describe("plain text for rich blocks", () => {
  const paragraph = (text: string) => ({ type: "paragraph", content: [{ type: "text", text }] });

  test("keeps table rows and cells readable", () => {
    const row = (...cells: string[]) => ({
      type: "tableRow",
      content: cells.map((cell) => ({ type: "tableCell", content: [paragraph(cell)] })),
    });
    expect(
      bodyText({
        type: "doc",
        content: [{ type: "table", content: [row("a", "b"), row("c", "d")] }],
      }),
    ).toBe("a | b\nc | d");
  });

  test("describes images without leaking embedded data", () => {
    const image = (src: string, alt: string | null) => ({ type: "image", attrs: { src, alt } });
    expect(
      bodyText({
        type: "doc",
        content: [
          image("data:image/png;base64,aGVsbG8=", "Chart"),
          image("https://example.test/a.png", null),
          { type: "horizontalRule" },
          { type: "codeBlock", content: [{ type: "text", text: "let x;" }] },
        ],
      }),
    ).toBe("[Image: Chart]\n[Image] <https://example.test/a.png>\n---\nlet x;");
  });
});
