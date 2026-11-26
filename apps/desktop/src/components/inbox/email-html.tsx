import { useEffect, useMemo, useRef, useState } from "react";
import { useFrameReady } from "./hooks/use-frame-ready";

export type EmailResourcePolicy = { remoteImages: boolean; remoteStyles: boolean };

/**
 * The only script a frame runs. Both CSPs allow it by hash; any other script is denied.
 *
 * - Mail wider than the frame is zoomed out to fit, as other clients do, and the document
 *   height is reported so the frame can grow to fit and the reader scrolls as one page.
 * - In dark mode, light backgrounds and borders are darkened and dark text is lightened,
 *   keeping each hue, so mail designed only for light mode reads like the rest of the app.
 *   Colors that already suit a dark page, including a message's own dark-mode styles, are
 *   left alone, as is everything over a background image. Leaving dark mode restores them.
 * - A clicked link is reported to the app instead of navigating the frame, and hovering one
 *   shows where it goes.
 * - Key presses are reported to the app too, so shortcuts and the command palette work while
 *   the message has focus. The frame still handles them, so copying a selection works.
 */
export const FRAME_SCRIPT = `(() => {
  const root = document.documentElement;
  const body = document.body;
  const fit = () => {
    body.style.zoom = "";
    for (let i = 0; i < 3 && root.scrollWidth > root.clientWidth; i++) {
      body.style.zoom = ((+body.style.zoom || 1) * root.clientWidth) / root.scrollWidth;
    }
    parent.postMessage({ hotkeyEmailHeight: Math.ceil(root.getBoundingClientRect().height) }, "*");
  };
  const linear = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  const parseColor = (value) => /^rgba?\\(([\\d.]+),? ([\\d.]+),? ([\\d.]+)(?:,? \\/? ?([\\d.]+))?\\)$/.exec(value);
  const channels = (color) => color.slice(1, 4).map((part) => part / 255);
  const luminance = ([r, g, b]) => 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
  const recolor = (value, applies, lightness) => {
    const match = parseColor(value);
    if (!match || match[4] === "0") return null;
    const [r, g, b] = channels(match);
    if (!applies(luminance([r, g, b]))) return null;
    const max = Math.max(r, g, b);
    const min = Math.min(r, g, b);
    const range = max - min;
    const l = (max + min) / 2;
    const s = range && range / (1 - Math.abs(2 * l - 1));
    const h = !range ? 0 : max === r ? ((g - b) / range + 6) % 6 : max === g ? (b - r) / range + 2 : (r - g) / range + 4;
    const target = lightness(l);
    const chroma = s * Math.min(target, 1 - target);
    const part = (n) => {
      const k = (n + h * 2) % 12;
      return Math.round((target - chroma * Math.max(-1, Math.min(k - 3, 9 - k, 1))) * 255);
    };
    return "rgb(" + part(0) + " " + part(8) + " " + part(4) + (match[4] ? " / " + match[4] : "") + ")";
  };
  const isLight = (luminance) => luminance > 0.25;
  const isDark = (luminance) => luminance < 0.18;
  let restore = [];
  const darken = () => {
    const changes = [];
    const visit = (element) => {
      const style = getComputedStyle(element);
      if (style.backgroundImage !== "none") return;
      const change = (property, value) => value && changes.push([element, property, value]);
      change("background-color", recolor(style.backgroundColor, isLight, (l) => 0.04 + (1 - l) * 0.45));
      change("color", recolor(style.color, isDark, (l) => 0.92 - l * 0.5));
      for (const side of ["top", "right", "bottom", "left"]) {
        const border = "border-" + side;
        if (style.getPropertyValue(border + "-width") !== "0px") {
          change(border + "-color", recolor(style.getPropertyValue(border + "-color"), isLight, (l) => 0.16 + (1 - l) * 0.4));
        }
      }
      for (const child of element.children) visit(child);
    };
    visit(body);
    apply(changes);
  };
  const apply = (changes) => {
    for (const [element, property, value] of changes) {
      restore.push([element, property, element.style.getPropertyValue(property), element.style.getPropertyPriority(property)]);
      element.style.setProperty(property, value, "important");
    }
  };
  const hasPaintedColumns = (table) =>
    Array.from(table.querySelectorAll(":scope > col, :scope > colgroup, :scope > colgroup > col")).some((column) => {
      const style = getComputedStyle(column);
      return style.display !== "none" &&
        (style.backgroundImage !== "none" || parseColor(style.backgroundColor)?.[4] !== "0");
    });
  const repairContrast = (canvasLuminance) => {
    const changes = [];
    const repairedBackgrounds = [];
    const visit = (element, ancestorBackground, repairedParentColor) => {
      const style = getComputedStyle(element);
      if (style.display === "none") return;
      const color = style.color;
      const paint = parseColor(style.backgroundColor);
      const alpha = paint ? Number(paint[4] ?? 1) : NaN;
      let background = null;
      if (style.backgroundImage === "none") {
        if (alpha === 0) background = ancestorBackground;
        if (alpha === 1) background = style.display === "contents" ? ancestorBackground : luminance(channels(paint));
      }
      let replacement;
      const text = parseColor(color);
      if (background !== null && text && Number(text[4] ?? 1) === 1 && style.visibility === "visible") {
        const foreground = luminance(channels(text));
        const bothLight = foreground >= 0.95 && background >= 0.95;
        const bothDark = foreground <= 0.01 && background <= 0.01;
        if (bothLight || bothDark) {
          for (const node of element.childNodes) {
            if (node.nodeType === Node.TEXT_NODE && node.textContent.trim()) {
              replacement = bothLight ? "#1b1b1f" : "#e8e8ea";
              break;
            }
          }
        }
      }
      if (replacement && alpha === 1) {
        repairedBackgrounds.push([element, "background-color", style.backgroundColor]);
      }
      if (replacement || color === repairedParentColor) {
        changes.push([element, "color", replacement ?? color]);
      }
      const childBackground = element.localName === "table" && hasPaintedColumns(element) ? null : background;
      for (const child of element.children) visit(child, childBackground, replacement ? color : undefined);
    };
    visit(root, canvasLuminance, undefined);
    apply(changes);
    apply(repairedBackgrounds.filter(([element, , background]) => getComputedStyle(element).backgroundColor !== background));
  };
  const undo = () => {
    for (const [element, property, value, priority] of restore.reverse()) element.style.setProperty(property, value, priority);
    restore = [];
  };
  const scheme = matchMedia("(prefers-color-scheme: dark)");
  const theme = () => {
    undo();
    if (scheme.matches) darken();
    repairContrast(scheme.matches ? 0 : 1);
  };
  scheme.addEventListener("change", theme);
  for (const link of document.querySelectorAll("a[href]")) link.title ||= link.href;
  addEventListener("click", (event) => {
    const link = event.target.closest?.("a[href]");
    if (!link) return;
    event.preventDefault();
    parent.postMessage({ hotkeyOpenLink: link.href }, "*");
  });
  addEventListener("contextmenu", (event) => event.preventDefault());
  addEventListener("keydown", (event) => {
    if (event.isComposing) return;
    const { key, code, metaKey, ctrlKey, altKey, shiftKey, repeat } = event;
    parent.postMessage({ hotkeyKeyDown: { key, code, metaKey, ctrlKey, altKey, shiftKey, repeat } }, "*");
  });
  addEventListener("load", fit);
  new ResizeObserver(fit).observe(root);
  fit();
  theme();
})()`;
/** `sha256-` + base64 digest of FRAME_SCRIPT; a test compares it with the script and the app CSP. */
export const FRAME_SCRIPT_HASH = "sha256-DNiOhwfx0AKQm7CSxT7tmSj9bCDotsNXK+LMC4UtZJs=";

/**
 * Defaults a mail client supplies before the message's own CSS. The canvas has no gutter, so
 * text lines up with the message header: white in light mode, and in dark mode the reader's
 * own background, with the script recoloring what the message paints. Templates that stretch
 * the page to the viewport height would pin the frame at its current height, so the document
 * always takes its content height. Images outside tables fit the frame, keeping their
 * proportions only when the message gives both dimensions: a lone height attribute is the
 * size the message wants. Images inside tables keep the size the message gives them, because
 * a percentage max-width there resolves against auto-sized cells and shrinks them.
 */
const FRAME_BASE_STYLE = [
  ":root{color-scheme:light}",
  "html:root{overflow-y:hidden;height:auto!important;min-height:0!important}",
  "html:root>body{height:auto!important;min-height:0!important}",
  'body{display:flow-root;margin:0;background:#fff;color:#1b1b1f;font:14px/1.4 -apple-system,"Helvetica Neue",Helvetica,Arial,sans-serif;overflow-wrap:break-word;-webkit-text-size-adjust:none}',
  "a{color:#15c;text-decoration:underline}",
  "@media (prefers-color-scheme:dark){:root{color-scheme:dark}body{background:transparent;color:#e8e8ea}a{color:#8ab4f8}}",
  "pre{white-space:pre-wrap}",
  "img:not(table img){max-width:100%}",
  "img[width][height]:not(table img){height:auto}",
].join("");

const MAX_FRAME_HEIGHT = 100_000;
/** Longer addresses are not links a person clicks; Rust applies the same limit. */
const MAX_LINK_LENGTH = 8 * 1024;
const KEY_MODIFIERS = ["metaKey", "ctrlKey", "altKey", "shiftKey", "repeat"] as const;

/** A key press the frame reported, rebuilt from bounded fields only. */
function reportedKeyDown(value: unknown): KeyboardEvent | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const { key, code } = value as Record<string, unknown>;
  if (typeof key !== "string" || typeof code !== "string" || key.length > 32 || code.length > 32) {
    return null;
  }
  const init: KeyboardEventInit = { key, code, bubbles: true, cancelable: true };
  for (const name of KEY_MODIFIERS) {
    init[name] = (value as Record<string, unknown>)[name] === true;
  }
  return new KeyboardEvent("keydown", init);
}

/**
 * Sanitizer output stays in an opaque-origin frame, never in the application DOM. A link
 * the person clicks there reaches `onOpenLink` as its address; the frame never navigates.
 */
export function EmailHtml({
  html,
  remoteImages,
  remoteStyles,
  onOpenLink,
  onReadyChange,
}: {
  html: string;
  onOpenLink: (href: string) => void;
  /**
   * Called with true once the frame has loaded, images and fonts included, and reported its
   * height, and with false when that document is replaced or the frame goes away.
   */
  onReadyChange?: (ready: boolean) => void;
} & EmailResourcePolicy) {
  const document = useMemo(() => {
    // Images embedded in the message arrive as data: URLs and are never remote requests.
    const images = remoteImages ? "data: https:" : "data:";
    const styles = remoteStyles ? "'unsafe-inline' https:" : "'unsafe-inline'";
    // Remote fonts come with remote styles; fonts embedded in the message are always allowed.
    const fonts = remoteStyles ? "data: https:" : "data:";
    return `<!doctype html><html><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src '${FRAME_SCRIPT_HASH}'; connect-src 'none'; img-src ${images}; media-src 'none'; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; font-src ${fonts}; style-src ${styles}">
<meta name="referrer" content="no-referrer">
<meta http-equiv="x-dns-prefetch-control" content="off">
<style>${FRAME_BASE_STYLE}</style>
</head><body>${html}<script>${FRAME_SCRIPT}</script></body></html>`;
  }, [html, remoteImages, remoteStyles]);
  const frame = useRef<HTMLIFrameElement>(null);
  // A placeholder height until the frame reports its real one.
  const [height, setHeight] = useState<number | null>(null);
  const openLink = useRef(onOpenLink);
  openLink.current = onOpenLink;
  const markFrame = useFrameReady(onReadyChange, document);
  useEffect(() => {
    const onMessage = (event: MessageEvent) => {
      if (event.source !== frame.current?.contentWindow) {
        return;
      }
      const reported: unknown = event.data?.hotkeyEmailHeight;
      if (typeof reported === "number" && Number.isFinite(reported) && reported >= 0) {
        setHeight(Math.min(Math.ceil(reported), MAX_FRAME_HEIGHT));
        markFrame("sized");
      }
      const link: unknown = event.data?.hotkeyOpenLink;
      if (typeof link === "string" && link.length <= MAX_LINK_LENGTH) {
        openLink.current(link);
      }
      // Replayed on the frame element, so the app's shortcuts see a key press in the reader.
      const keyDown = reportedKeyDown(event.data?.hotkeyKeyDown);
      if (keyDown) {
        frame.current?.dispatchEvent(keyDown);
      }
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, [markFrame]);
  return (
    <iframe
      ref={frame}
      // Hidden until the frame reports its height, so the message never shows at a guessed size.
      style={{ height: height ?? 240, visibility: height === null ? "hidden" : undefined }}
      key={`${remoteImages}:${remoteStyles}`}
      title="Email content"
      sandbox="allow-scripts"
      referrerPolicy="no-referrer"
      onLoad={() => markFrame("loaded")}
      srcDoc={document}
      className="email-frame"
    />
  );
}
