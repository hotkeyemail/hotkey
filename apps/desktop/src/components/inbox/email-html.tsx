export type EmailResourcePolicy = { remoteImages: boolean; remoteStyles: boolean };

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
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'none'; connect-src 'none'; img-src ${images}; media-src 'none'; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; font-src 'none'; style-src ${styles}">
<meta name="referrer" content="no-referrer">
<style>:root{color-scheme:light}body{background:#fff;color:#1b1b1f;font:14px/1.55 system-ui;overflow-wrap:anywhere;margin:12px}img{max-width:100%;height:auto}table{max-width:100%}</style>
</head><body>${html}</body></html>`;
  return (
    <iframe
      key={`${remoteImages}:${remoteStyles}`}
      title="Email content"
      sandbox=""
      referrerPolicy="no-referrer"
      srcDoc={document}
      className="email-frame"
    />
  );
}
