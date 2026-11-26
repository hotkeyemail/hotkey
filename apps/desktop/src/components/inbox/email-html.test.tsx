import { expect, test } from "bun:test";
import { createHash } from "node:crypto";
import { runInNewContext } from "node:vm";
import { renderToStaticMarkup } from "react-dom/server";
import config from "../../../src-tauri/tauri.conf.json";
import { EmailHtml, FRAME_SCRIPT, FRAME_SCRIPT_HASH } from "./email-html";

test("the height reporter's hash matches the script and both content policies", () => {
  const digest = `sha256-${createHash("sha256").update(FRAME_SCRIPT).digest("base64")}`;
  expect(FRAME_SCRIPT_HASH).toBe(digest);
  expect(config.app.security.csp).toContain(`'${digest}'`);
  expect(config.app.security.devCsp).toContain(`'${digest}'`);
  expect(FRAME_SCRIPT).not.toContain("fetch");
});

test("the message frame suppresses the webview context menu", () => {
  const frame = new EventTarget();
  runInNewContext(FRAME_SCRIPT, {
    document: {
      documentElement: {
        scrollWidth: 0,
        clientWidth: 0,
        getBoundingClientRect: () => ({ height: 0 }),
      },
      body: { style: {} },
      querySelectorAll: () => [],
    },
    matchMedia: () => new EventTarget(),
    getComputedStyle: () => ({ display: "none" }),
    addEventListener: frame.addEventListener.bind(frame),
    parent: { postMessage: () => {} },
    ResizeObserver: class {
      observe() {}
    },
  });
  const event = new Event("contextmenu", { cancelable: true });
  frame.dispatchEvent(event);
  expect(event.defaultPrevented).toBe(true);
});

test("mail is confined to a frame with only the hashed height script, no origin, navigation or network", () => {
  const markup = renderToStaticMarkup(
    <EmailHtml
      html="<p>Message</p>"
      remoteImages={false}
      remoteStyles={false}
      onOpenLink={() => {}}
    />,
  );
  expect(markup).toContain('sandbox="allow-scripts"');
  expect(markup).toContain(`script-src &#x27;${FRAME_SCRIPT_HASH}&#x27;`);
  expect(markup).toContain('referrerPolicy="no-referrer"');
  expect(markup).toContain("default-src");
  expect(markup).toContain("connect-src");
  expect(markup).not.toContain("allow-same-origin");
  expect(markup).not.toContain("allow-top-navigation");
  expect(markup).not.toContain("allow-popups");
  expect(markup).not.toContain("allow-forms");
});

for (const remoteImages of [false, true]) {
  for (const remoteStyles of [false, true]) {
    test(`resource policy: images ${remoteImages}, styles ${remoteStyles}`, () => {
      const markup = renderToStaticMarkup(
        <EmailHtml
          html="<style>p{color:red}</style><p>Mail</p>"
          remoteImages={remoteImages}
          remoteStyles={remoteStyles}
          onOpenLink={() => {}}
        />,
      );
      expect(markup).toContain(remoteImages ? "img-src data: https:" : "img-src data:;");
      expect(markup).toContain(
        remoteStyles
          ? "style-src &#x27;unsafe-inline&#x27; https:"
          : "style-src &#x27;unsafe-inline&#x27;&quot;",
      );
      expect(markup).toContain(remoteStyles ? "font-src data: https:;" : "font-src data:;");
      expect(markup).toContain(`script-src &#x27;${FRAME_SCRIPT_HASH}&#x27;`);
      expect(markup).toContain("connect-src &#x27;none&#x27;");
      expect(markup).not.toContain("allow-same-origin");
    });
  }
}
