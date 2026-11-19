/** Sanitizer output stays in an opaque-origin frame with no app or network access. */
export function EmailHtml({ html }: { html: string }) {
  const document = `<!doctype html><html><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'none'; connect-src 'none'; img-src 'none'; media-src 'none'; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; style-src 'unsafe-inline'">
<meta name="referrer" content="no-referrer">
<style>body{font:16px/1.6 system-ui;overflow-wrap:anywhere;margin:8px}img{max-width:100%}table{max-width:100%}</style>
</head><body>${html}</body></html>`;
  return (
    <iframe
      title="Email content"
      sandbox=""
      referrerPolicy="no-referrer"
      srcDoc={document}
      style={{ width: "100%", height: "60vh", border: 0 }}
    />
  );
}
