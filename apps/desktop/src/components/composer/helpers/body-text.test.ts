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
