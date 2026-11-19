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
await Bun.write(process.argv[3], JSON.stringify(fixtures));
