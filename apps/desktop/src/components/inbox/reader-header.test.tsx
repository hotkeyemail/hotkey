import { expect, test } from "bun:test";
import { renderToStaticMarkup } from "react-dom/server";
import { ReaderHeader } from "./reader-header";

test("the header repeats the subject without announcing it a second time", () => {
  const markup = renderToStaticMarkup(<ReaderHeader subject="Quarterly plan" visible />);
  expect(markup).toContain("Quarterly plan");
  expect(markup).toContain('aria-hidden="true"');
  expect(markup).toContain('data-visible="true"');
});

test("the header starts hidden", () => {
  const markup = renderToStaticMarkup(<ReaderHeader subject="Quarterly plan" visible={false} />);
  expect(markup).toContain('data-visible="false"');
});

test("the header places a sender logo before the subject", () => {
  const markup = renderToStaticMarkup(
    <ReaderHeader subject="Quarterly plan" visible logo={<img alt="" />} />,
  );
  expect(markup.indexOf("<img")).toBeGreaterThan(-1);
  expect(markup.indexOf("<img")).toBeLessThan(markup.indexOf("Quarterly plan"));
});
