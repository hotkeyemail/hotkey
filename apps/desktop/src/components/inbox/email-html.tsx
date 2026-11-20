import { useEffect, useRef, useState } from "react";

export type EmailResourcePolicy = { remoteImages: boolean; remoteStyles: boolean };

/**
 * The only script a frame runs. Mail wider than the frame is zoomed out to fit, as other
 * clients do, and the document height is reported so the frame can grow to fit and the reader
 * scrolls as one page. Both CSPs allow it by hash; any other script is denied.
 */
export const FRAME_SCRIPT = `(()=>{const d=document.documentElement,b=document.body,s=()=>{b.style.zoom="";for(let i=0;i<3&&d.scrollWidth>d.clientWidth;i++)b.style.zoom=(+b.style.zoom||1)*d.clientWidth/d.scrollWidth;parent.postMessage({hotkeyEmailHeight:Math.ceil(d.getBoundingClientRect().height)},"*")};addEventListener("load",s);new ResizeObserver(s).observe(d);s()})()`;
/** `sha256-` + base64 digest of FRAME_SCRIPT; a test compares it with the script and the app CSP. */
export const FRAME_SCRIPT_HASH = "sha256-I1MtpZEBH8NfF6X+xeeQLmh7hFidW9lpB27BgLCv/ho=";

/**
 * Defaults a mail client supplies before the message's own CSS. The canvas is white and has
 * no gutter, so text lines up with the message header; in dark mode it becomes an inset light
 * sheet. Templates that stretch the page to the viewport height would pin the frame at its
 * current height, so the document always takes its content height. Images outside tables fit
 * the frame, keeping their proportions only when the message gives both dimensions: a lone
 * height attribute is the size the message wants. Images inside tables keep the size the
 * message gives them, because a percentage max-width there resolves against auto-sized cells
 * and shrinks them. Anchors are inert but keep looking like links.
 */
const FRAME_BASE_STYLE = [
  ":root{color-scheme:light}",
  "html:root{overflow-y:hidden;height:auto!important;min-height:0!important}",
  "html:root>body{height:auto!important;min-height:0!important}",
  'body{display:flow-root;margin:0;background:#fff;color:#1b1b1f;font:14px/1.4 -apple-system,"Helvetica Neue",Helvetica,Arial,sans-serif;overflow-wrap:break-word;-webkit-text-size-adjust:none}',
  "@media (prefers-color-scheme:dark){body{padding:20px}}",
  "a{color:#15c;text-decoration:underline}",
  "pre{white-space:pre-wrap}",
  "img:not(table img){max-width:100%}",
  "img[width][height]:not(table img){height:auto}",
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
