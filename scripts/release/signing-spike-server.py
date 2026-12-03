import json
import ssl
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

artifacts, certificate, key = map(Path, sys.argv[1:])
installed, update = (artifacts / "versions.txt").read_text().splitlines()
archive = artifacts / update / "Hotkey.app.tar.gz"
update_route = f"/v1/nightly/darwin/aarch64/{installed}"
download_route = "/Hotkey.app.tar.gz"
offer = json.dumps({
    "version": update,
    "url": f"https://localhost:8443{download_route}",
    "signature": archive.with_suffix(".gz.sig").read_text().strip(),
}).encode()


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == update_route:
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(offer)))
            self.end_headers()
            self.wfile.write(offer)
        elif self.path == download_route:
            self.send_response(200)
            self.send_header("Content-Type", "application/gzip")
            self.send_header("Content-Length", str(archive.stat().st_size))
            self.end_headers()
            with archive.open("rb") as payload:
                self.wfile.write(payload.read())
        else:
            self.send_response(204)
            self.end_headers()


with ThreadingHTTPServer(("127.0.0.1", 8443), Handler) as server:
    tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    tls.load_cert_chain(certificate, key)
    server.socket = tls.wrap_socket(server.socket, server_side=True)
    server.serve_forever()
