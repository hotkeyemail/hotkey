"""Opt-in native WebKit check using synthetic mail and an ephemeral localhost TLS server."""
import base64
import http.server
import json
import os
from pathlib import Path
import platform
import shutil
import ssl
import subprocess
import tempfile
import threading
import urllib.parse

SCRIPTS = Path(__file__).resolve().parent
REQUESTS = []


class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        REQUESTS.append({"path": self.path, "referer": self.headers.get("Referer")})
        path = urllib.parse.urlparse(self.path)
        if path.path == "/img":
            self.send_response(302)
            self.send_header("Location", "/image-final?" + path.query)
            self.end_headers()
            return
        self.send_response(200)
        if path.path in ("/css", "/nested"):
            self.send_header("Content-Type", "text/css")
            self.end_headers()
            if path.path == "/css":
                self.wfile.write((f'@import url("/nested?{path.query}");'
                                  f'p{{background-image:url("/css-background?{path.query}");'
                                  'font-family:fixture}'
                                  f'@font-face{{font-family:fixture;src:url("/font?{path.query}")}}').encode())
            else:
                self.wfile.write(b"body{color:rgb(12,34,56)}")
        else:
            self.send_header("Content-Type", "image/png")
            self.end_headers()
            self.wfile.write(base64.b64decode(
                "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+j8S8AAAAASUVORK5CYII="))

    def log_message(self, *_args):
        pass


def run():
    if platform.system() != "Darwin":
        raise SystemExit("This opt-in check requires macOS and the installed Xcode SDK.")
    bun = shutil.which("bun")
    if bun is None:
        raise SystemExit("Put the repository's pinned Bun on PATH first.")
    env = dict(os.environ)
    xcode = "/Applications/Xcode.app/Contents/Developer"
    if Path(xcode).exists():
        env.setdefault("DEVELOPER_DIR", xcode)
    sdk = subprocess.check_output(["xcrun", "--sdk", "macosx", "--show-sdk-path"], env=env, text=True).strip()
    swift = subprocess.check_output(["xcrun", "--find", "swift"], env=env, text=True).strip()
    with tempfile.TemporaryDirectory(prefix="hotkey-html-isolation-") as temporary:
        root = Path(temporary)
        subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes",
                        "-keyout", str(root / "key.pem"), "-out", str(root / "cert.pem"),
                        "-days", "1", "-subj", "/CN=localhost"], check=True, capture_output=True)
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(root / "cert.pem", root / "key.pem")
        server.socket = context.wrap_socket(server.socket, server_side=True)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            fixtures = root / "fixtures.json"
            subprocess.run([bun, str(SCRIPTS / "fixtures.tsx"), str(server.server_port), str(fixtures)], check=True)
            result = subprocess.run([swift, "-sdk", sdk, "-target",
                                     f"{platform.machine()}-apple-macosx15.0",
                                     str(SCRIPTS / "check.swift"), str(fixtures)],
                                    env=env, capture_output=True, text=True, timeout=60)
            print(result.stdout, end="")
            if result.returncode:
                print(result.stderr)
                raise SystemExit(result.returncode)
            lines = result.stdout.strip().splitlines()
            assert len(lines) == 9, "Each resource-policy combination, layout and color case must finish"
            states = {}
            for line in lines:
                key, state = line.split(" ", 1)
                state = json.loads(state)
                states[key] = state
                assert state["isolated"] and not state["scriptRan"] and state["framePresent"]
                assert state["heights"] > 0, "the frame must report its height"
            assert abs(states["layout"]["lastHeight"] - 2000 / 3) <= 2, states["layout"]
            assert 40 <= states["image-height"]["lastHeight"] <= 50, states["image-height"]
            link = "https://example.test/path"
            light, dark = states["light-colors"], states["dark-colors"]
            for state in (light, dark):
                probe = state["probe"]
                assert probe and probe["prevented"] and probe["title"] == link, state
                assert state["links"] == [link] and state["framePresent"], state
                assert state["keys"] == [{"key": "k", "code": "KeyK", "metaKey": True, "ctrlKey": False,
                                          "altKey": False, "shiftKey": False, "repeat": False}], state
            assert light["probe"]["background"] == "rgb(255, 255, 255)", light
            assert light["probe"]["text"] == "rgb(0, 0, 0)", light
            assert dark["probe"]["background"] == "rgb(10, 10, 10)", dark
            assert dark["probe"]["text"] == "rgb(235, 235, 235)", dark
            assert dark["probe"]["border"] not in ("rgb(221, 221, 221)", light["probe"]["border"]), dark
            assert dark["probe"]["link"] != light["probe"]["link"], dark
            assert dark["probe"]["kept"] == "rgb(17, 34, 51)", dark
            assert dark["probe"]["overImage"] == "rgb(0, 0, 0)", dark
            assert light["probe"]["whiteOnCanvas"] == "rgb(27, 27, 31)", light
            assert light["probe"]["whiteOnWhite"] == "rgb(27, 27, 31)", light
            assert light["probe"]["blackOnBlack"] == "rgb(232, 232, 234)", light
            assert light["probe"]["overColumn"] == "rgb(0, 0, 0)", light
            assert light["probe"]["overOpaqueCell"] == "rgb(232, 232, 234)", light
            assert light["probe"]["currentColorBackground"] == "rgb(255, 255, 255)", light
            assert light["probe"]["currentColorText"] == "rgb(27, 27, 31)", light
            assert light["probe"]["currentColorChild"] == "rgb(0, 0, 0)", light
            assert dark["probe"]["whiteOnCanvas"] == "rgb(255, 255, 255)", dark
            assert dark["probe"]["whiteOnWhite"] == "rgb(255, 255, 255)", dark
            assert dark["probe"]["blackOnBlack"] == "rgb(235, 235, 235)", dark
            assert light["probe"]["overContents"] == "rgb(0, 0, 0)", light
            for state in (light, dark):
                assert state["probe"]["inheritedOnBlack"] == "rgb(255, 255, 255)", state
                assert state["probe"]["overGradient"] == "rgb(255, 255, 255)", state
            for images in [False, True]:
                for styles in [False, True]:
                    key = f"{str(images).lower()}-{str(styles).lower()}"
                    paths = [urllib.parse.urlparse(request["path"]).path for request in REQUESTS
                             if urllib.parse.parse_qs(urllib.parse.urlparse(request["path"]).query).get("case") == [key]]
                    for image_path in ("/img", "/image-final", "/background"):
                        assert (image_path in paths) == images, (key, paths)
                    for css_path in ("/css", "/nested"):
                        assert (css_path in paths) == styles, (key, paths)
                    assert ("/css-background" in paths) == (images and styles), (key, paths)
                    assert ("/font" in paths) == styles, (key, paths)
                    assert "/fetch" not in paths, (key, paths)
            assert all(request["referer"] is None for request in REQUESTS)
            print("PASS: WebKit resource matrix, redirects, CSS imports/backgrounds, hostile script denial, fonts only with remote styles, hashed height reporter, fit-to-width content height, attribute image sizes, dark-mode recoloring, solid-background text contrast, height reporting after theme failure, link clicks reported without navigation, key presses reported to the app, opaque origin and no-referrer")
        finally:
            server.shutdown()
            server.server_close()


if __name__ == "__main__":
    run()
