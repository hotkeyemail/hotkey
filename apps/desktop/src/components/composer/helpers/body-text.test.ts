import { expect, test } from "bun:test";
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
