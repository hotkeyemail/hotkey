import { expect, test } from "bun:test";
import { renderToStaticMarkup } from "react-dom/server";
import { EmailHtml } from "./email-html";

test("mail is confined to a frame without script, origin, navigation or network grants", () => {
  const markup = renderToStaticMarkup(<EmailHtml html="<p>Message</p>" />);
  expect(markup).toContain('sandbox=""');
  expect(markup).toContain('referrerPolicy="no-referrer"');
  expect(markup).toContain("default-src");
  expect(markup).toContain("connect-src");
  expect(markup).not.toContain("allow-scripts");
  expect(markup).not.toContain("allow-same-origin");
});
