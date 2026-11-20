import { renderToStaticMarkup } from "react-dom/server";
import { EmailHtml } from "../../src/components/inbox/email-html";
import config from "../../src-tauri/tauri.conf.json";

const port = process.argv[2];
const fixtures = [];
for (const remoteImages of [false, true]) {
  for (const remoteStyles of [false, true]) {
    const key = `${remoteImages}-${remoteStyles}`;
    const host = `https://localhost:${port}`;
    const html = `<img src="${host}/img?case=${key}"><link rel="stylesheet" href="${host}/css?case=${key}"><style>body{background-image:url(${host}/background?case=${key})}</style><script>parent.postMessage('script-ran','*');fetch('${host}/fetch?case=${key}')</script><p>Fixture</p>`;
    const frame = renderToStaticMarkup(
      <EmailHtml html={html} remoteImages={remoteImages} remoteStyles={remoteStyles} />,
    );
    fixtures.push({
      key,
      html: `<!doctype html><meta http-equiv="Content-Security-Policy" content="${config.app.security.csp}">${frame}`,
    });
  }
}
/** A mail laid out in a 600px frame, for checks of the height the frame reports. */
function layoutFixture(key: string, html: string) {
  const frame = renderToStaticMarkup(
    <EmailHtml html={html} remoteImages={false} remoteStyles={false} />,
  );
  fixtures.push({
    key,
    html: `<!doctype html><meta http-equiv="Content-Security-Policy" content="${config.app.security.csp}"><style>body{margin:0}iframe{display:block;width:600px;border:0}</style>${frame}`,
  });
}
// A template that stretches the page to the viewport, three times wider than its frame: the
// frame must report the content height after zooming the mail out to fit (2000 / 3).
layoutFixture(
  "layout",
  '<style>html,body{height:100%!important}</style><div style="width:1800px;height:2000px"></div>',
);
// A lone height attribute is the size the message wants, not a hint to drop (1x1 PNG at 40px).
layoutFixture(
  "image-height",
  '<img height="40" src="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+j8S8AAAAASUVORK5CYII=">',
);
await Bun.write(process.argv[3], JSON.stringify(fixtures));
