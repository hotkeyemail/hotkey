import { useEffect, useRef, useState } from "react";

export type EmailResourcePolicy = { remoteImages: boolean; remoteStyles: boolean };

/**
 * The only script a frame runs: it reports the content height so the frame can grow to fit
 * and the reader scrolls as one page. Both CSPs allow it by hash; any other script is denied.
 */
export const FRAME_SCRIPT = `(()=>{const s=()=>parent.postMessage({hotkeyEmailHeight:Math.ceil(document.body.getBoundingClientRect().height)},"*");addEventListener("load",s);new ResizeObserver(s).observe(document.body);s()})()`;
/** `sha256-` + base64 digest of FRAME_SCRIPT; a test compares it with the script and the app CSP. */
export const FRAME_SCRIPT_HASH = "sha256-22CQU+ECtggwtdOtayZclhVBU128DBRb+51HyklEtjA=";

/**
 * Defaults a mail client supplies before the message's own CSS: a neutral font, a gutter for
 * loose text, and fitting for images that sit outside table cells. Images inside cells keep
 * the size the message gives them; a percentage max-width there resolves against an
 * auto-sized cell and shrinks them.
 */
const FRAME_BASE_STYLE = [
  ":root{color-scheme:light}",
  "html{overflow-y:hidden}",
  'body{display:flow-root;background:#fff;color:#1b1b1f;font:14px/1.4 -apple-system,"Helvetica Neue",Arial,sans-serif;overflow-wrap:anywhere;margin:0;padding:16px 0}',
  // Layout tables and wrappers keep their backgrounds edge to edge; loose text gets the gutter.
  "body>:is(p,h1,h2,h3,h4,h5,h6,ul,ol,blockquote,pre){margin-inline:32px}",
  "img{border:0}",
  ":not(td,th)>img{max-width:100%;height:auto}",
  "table{max-width:100%}",
].join("");

const MAX_FRAME_HEIGHT = 100_000;

/** Sanitizer output stays in an opaque-origin frame, never in the application DOM. */
export function EmailHtml({
  html,
  remoteImages,
  remoteStyles,
}: { html: string } & EmailResourcePolicy) {
  // Images embedded in the message arrive as data: URLs and are never remote requests.
  const images = remoteImages ? "data: https:" : "data:";
  const styles = remoteStyles ? "'unsafe-inline' https:" : "'unsafe-inline'";
  const document = `<!doctype html><html><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src '${FRAME_SCRIPT_HASH}'; connect-src 'none'; img-src ${images}; media-src 'none'; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; font-src 'none'; style-src ${styles}">
<meta name="referrer" content="no-referrer">
<style>${FRAME_BASE_STYLE}</style>
</head><body>${html}<script>${FRAME_SCRIPT}</script></body></html>`;
  const frame = useRef<HTMLIFrameElement>(null);
  const [height, setHeight] = useState(240);
  useEffect(() => {
    const onMessage = (event: MessageEvent) => {
      const reported: unknown = event.data?.hotkeyEmailHeight;
      if (event.source !== frame.current?.contentWindow || typeof reported !== "number") {
        return;
      }
      if (Number.isFinite(reported) && reported >= 0) {
        setHeight(Math.min(Math.ceil(reported), MAX_FRAME_HEIGHT));
      }
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, []);
  return (
    <iframe
      ref={frame}
      style={{ height }}
      key={`${remoteImages}:${remoteStyles}`}
      title="Email content"
      sandbox="allow-scripts"
      referrerPolicy="no-referrer"
      srcDoc={document}
      className="email-frame"
    />
  );
}
