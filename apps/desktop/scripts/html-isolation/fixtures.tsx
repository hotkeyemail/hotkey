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
      <EmailHtml
        html={html}
        remoteImages={remoteImages}
        remoteStyles={remoteStyles}
        onOpenLink={() => {}}
      />,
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
    <EmailHtml html={html} remoteImages={false} remoteStyles={false} onOpenLink={() => {}} />,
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
// Mail written for light mode, with a link: in dark mode its light background and border are
// darkened and its dark text lightened, while a dark block and text over a background image
// keep their colors. In both modes a click is reported to the app and the frame stays put.
const colors = `<div id="probe" style="background:#fff;color:#000;border:1px solid #ddd">Text <a id="link" href="https://example.test/path">link</a></div><div id="kept" style="background:#123">Dark</div><div style="background-image:url(data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+j8S8AAAAASUVORK5CYII=)"><p id="over-image" style="color:#000">On an image</p></div>`;
const contrast = [
  '<p id="white-on-canvas" style="color:white">On the canvas</p>',
  '<div style="background:white;color:white"><p id="white-on-white">On white</p></div>',
  '<table style="background:black;color:black"><tr><td><span id="black-on-black">On black</span></td></tr></table>',
  '<div style="background:white;color:white">White section <span id="inherited-on-black" style="background:black">On black</span></div>',
  '<table style="background:black;color:black"><colgroup><col style="background:white"></colgroup><tr><td id="over-column">On a white column</td><td id="over-opaque-cell" style="background:black">On a black cell</td></tr></table>',
  '<style>#current-color{color:white;background:currentColor}</style><div id="current-color">Heading <span id="current-color-child" style="color:black">On white</span></div>',
  '<div id="over-contents" style="display:contents;background:black;color:black">Readable</div>',
  '<div style="background:linear-gradient(white,black);color:white"><p id="over-gradient">On a gradient</p></div>',
].join("");
layoutFixture("light-colors", colors + contrast);
layoutFixture("dark-colors", colors + contrast);
layoutFixture("theme-failure", '<p id="theme-failure">Preview survives theme failure</p>');
await Bun.write(process.argv[3], JSON.stringify(fixtures));
