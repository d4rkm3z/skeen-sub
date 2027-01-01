"""Exercise the CLI against a local TLS server using synthetic subscriptions."""

import argparse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import ssl
import subprocess
import tempfile
import threading
import time


FIXTURES = Path(__file__).resolve().parent / "fixtures" / "subscriptions"
TOKEN = "SYNTHETIC_HTTPS_TOKEN"
LIMIT = 1024 * 1024


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def do_GET(self):
        self.close_connection = True
        self.server.requests.append((self.path, self.headers.get("User-Agent")))
        route, _, token = self.path.lstrip("/").partition("/")
        if token != TOKEN:
            self.reply(403, b"wrong token")
        elif route == "feed":
            self.reply(200, (FIXTURES / "vless-base64.txt").read_bytes())
        elif route == "redirect":
            self.reply(302, TOKEN.encode(), Location=f"/target/{TOKEN}")
        elif route == "unauthorized":
            self.reply(401, TOKEN.encode())
        elif route == "oversized":
            self.reply(200, b"x" * (LIMIT + 1))
        elif route == "chunked":
            self.send_response(200)
            self.send_header("Connection", "close")
            self.send_header("Transfer-Encoding", "chunked")
            self.end_headers()
            chunk = b"10000\r\n" + b"x" * 65536 + b"\r\n"
            try:
                for _ in range(17):
                    self.wfile.write(chunk)
                self.wfile.write(b"0\r\n\r\n")
            except OSError:
                pass
        elif route == "slow":
            self.server.release.wait(24)
        else:
            self.reply(500, TOKEN.encode())

    def reply(self, status, body, **headers):
        self.send_response(status)
        self.send_header("Connection", "close")
        self.send_header("Content-Length", str(len(body)))
        for key, value in headers.items():
            self.send_header(key, value)
        self.end_headers()
        try:
            self.wfile.write(body)
        except OSError:
            pass


def build_certificate(directory):
    ca = directory / "cert.pem"
    key = directory / "key.pem"
    subprocess.run(
        [
            "openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
            "-subj", "/CN=skeen-sub-loopback",
            "-addext", "subjectAltName=IP:127.0.0.1",
            "-keyout", str(key), "-out", str(ca),
        ],
        check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    return ca, key


def exercise(binary, checker, directory, ca, server):
    state = directory / "state"
    secret = directory / "source.url"
    secret.touch(mode=0o600)
    home = directory / "curl-home"
    home.mkdir()
    (home / ".curlrc").write_text("location\ninsecure\n")
    env = os.environ | {
        "CURL_HOME": str(home),
        "HTTPS_PROXY": "http://127.0.0.1:1",
        "NO_PROXY": "",
        "no_proxy": "",
        "SSLKEYLOGFILE": str(directory / "tls-keys.log"),
    }

    def update(route, *, host="127.0.0.1", trusted=True, suffix=""):
        secret.write_text(f"https://{host}:{server.server_port}/{route}/{TOKEN}\n{suffix}")
        command = [
            binary, "update", state, checker, FIXTURES / "sing-box-template.json",
            "proxy", "mock-a", FIXTURES / "vless-plain.txt",
            "--https", "mock-b", secret,
        ]
        if trusted:
            command += ["--ca-file", ca]
        result = subprocess.run(command, env=env, capture_output=True, timeout=25)
        for stream in (result.stdout, result.stderr):
            assert TOKEN.encode() not in stream
        return result

    untrusted = update("feed", trusted=False)
    assert untrusted.returncode != 0
    assert b"HTTPS TLS verification or handshake failed" in untrusted.stderr, untrusted.stderr
    assert not (state / "index.json").exists()

    published = update("feed")
    assert published.returncode == 0, published.stderr
    report = json.loads(published.stdout)
    assert report["result"] == "published"
    assert report["sources"]["mock-b"]["status"] == "fresh"
    config = state / report["config"]
    assert config.is_file()
    assert "mock-b@raw.example.invalid:443" in config.read_text()

    def stale(result, failure):
        assert result.returncode == 0, result.stderr
        summary = json.loads(result.stdout)
        assert summary["config"] == report["config"]
        source = summary["sources"]["mock-b"]
        assert source["status"] == "stale"
        assert source["failure"] == failure, source
        assert source["accepted_at_unix"] == report["sources"]["mock-b"]["accepted_at_unix"]

    stale(update("feed", host="localhost"), "https_tls")
    stale(update("redirect"), "https_redirect")
    assert not any(path.startswith("/target/") for path, _ in server.requests)
    stale(update("unauthorized"), "https_http")
    stale(update("oversized"), "https_size")
    stale(update("chunked"), "https_size")
    started = time.monotonic()
    stale(update("slow"), "https_timeout")
    assert time.monotonic() - started >= 14
    secret.chmod(0o644)
    before = len(server.requests)
    stale(update("feed"), "https_url")
    assert len(server.requests) == before
    secret.chmod(0o600)
    stale(update("feed", suffix="insecure\n"), "https_url")
    assert len(server.requests) == before
    recovered = json.loads(update("feed").stdout)
    assert recovered["config"] == report["config"]
    assert recovered["sources"]["mock-b"]["status"] == "fresh"
    assert "failure" not in recovered["sources"]["mock-b"]
    assert any(agent.startswith("skeen-sub/") for _, agent in server.requests if agent)
    assert not (directory / "tls-keys.log").exists()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--sing-box", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as work:
        directory = Path(work)
        if args.sing_box is None:
            checker = directory / "checker"
            checker.write_text("#!/bin/sh\n[ \"$1\" = check ] && [ \"$2\" = -c ] && [ -s \"$3\" ]\n")
            checker.chmod(0o700)
        else:
            checker = args.sing_box.resolve()
        ca, key = build_certificate(directory)
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(ca, key)
        with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
            server.requests = []
            server.release = threading.Event()
            server.socket = context.wrap_socket(server.socket, server_side=True)
            thread = threading.Thread(target=server.serve_forever)
            thread.start()
            try:
                exercise(args.binary.resolve(), checker, directory, ca, server)
            finally:
                server.release.set()
                server.shutdown()
                thread.join()
    print("Loopback HTTPS scenarios passed.")


if __name__ == "__main__":
    main()
