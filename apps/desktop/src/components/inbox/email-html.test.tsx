import { expect, test } from "bun:test";
import { renderToStaticMarkup } from "react-dom/server";
import { EmailHtml } from "./email-html";

test("mail is confined to a frame without script, origin, navigation or network grants", () => {
  const markup = renderToStaticMarkup(
    <EmailHtml html="<p>Message</p>" remoteImages={false} remoteStyles={false} />,
  );
  expect(markup).toContain('sandbox=""');
  expect(markup).toContain('referrerPolicy="no-referrer"');
  expect(markup).toContain("default-src");
  expect(markup).toContain("connect-src");
  expect(markup).not.toContain("allow-scripts");
  expect(markup).not.toContain("allow-same-origin");
});

for (const remoteImages of [false, true]) {
  for (const remoteStyles of [false, true]) {
    test(`resource policy: images ${remoteImages}, styles ${remoteStyles}`, () => {
      const markup = renderToStaticMarkup(
        <EmailHtml
          html="<style>p{color:red}</style><p>Mail</p>"
          remoteImages={remoteImages}
          remoteStyles={remoteStyles}
        />,
      );
      expect(markup).toContain(remoteImages ? "img-src https:" : "img-src &#x27;none&#x27;");
      expect(markup).toContain(
        remoteStyles
          ? "style-src &#x27;unsafe-inline&#x27; https:"
          : "style-src &#x27;unsafe-inline&#x27;&quot;",
      );
      expect(markup).toContain("script-src &#x27;none&#x27;");
      expect(markup).toContain("connect-src &#x27;none&#x27;");
      expect(markup).not.toContain("allow-scripts");
    });
  }
}
