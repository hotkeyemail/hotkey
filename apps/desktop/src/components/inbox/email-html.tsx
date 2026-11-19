export type EmailResourcePolicy = { remoteImages: boolean; remoteStyles: boolean };

/** Sanitizer output stays in an opaque-origin frame, never in the application DOM. */
export function EmailHtml({
  html,
  remoteImages,
  remoteStyles,
}: { html: string } & EmailResourcePolicy) {
  const images = remoteImages ? "https:" : "'none'";
  const styles = remoteStyles ? "'unsafe-inline' https:" : "'unsafe-inline'";
  const document = `<!doctype html><html><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'none'; connect-src 'none'; img-src ${images}; media-src 'none'; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; font-src 'none'; style-src ${styles}">
<meta name="referrer" content="no-referrer">
<style>body{font:16px/1.6 system-ui;overflow-wrap:anywhere;margin:8px}img{max-width:100%}table{max-width:100%}</style>
</head><body>${html}</body></html>`;
  return (
    <iframe
      key={`${remoteImages}:${remoteStyles}`}
      title="Email content"
      sandbox=""
      referrerPolicy="no-referrer"
      srcDoc={document}
      style={{ width: "100%", height: "60vh", border: 0 }}
    />
  );
}
