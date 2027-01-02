"""Run with python3 -m unittest discover -s gallery -p test_check_runtime.py."""

from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from check_runtime import check_runtime


REQUEST = b"GET /2018-06-01/runtime/invocation/next HTTP/1.1\r\nHost: {host}\r\n\r\n"


class RuntimeCheckTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def probe(self, request, action="sock.recv(1)", timeout=3):
        client = self.root / "client"
        client.write_text(f"""#!{sys.executable}
import os, socket, time
host = os.environ["AWS_LAMBDA_RUNTIME_API"]
sock = socket.create_connection(("127.0.0.1", int(host.split(":")[1])))
sock.sendall({request!r}.replace(b"{{host}}", host.encode()))
{action}
""")
        client.chmod(0o700)
        check_runtime(str(client), timeout=timeout)

    def test_waiting_client(self):
        self.probe(REQUEST)

    def test_reject_malformed(self):
        for request in (
            REQUEST.split(b" HTTP")[0] + b"\r\n",
            REQUEST.replace(b"next", b"wrong"),
            REQUEST.replace(b"HTTP/1.1", b"HTTP/9.9"),
            REQUEST[:-2],
            REQUEST.replace(b"Host:", b"Host"),
            REQUEST.replace(b"{host}", b"other"),
            REQUEST.replace(b"Host:", b"X: " + b"a" * 8192 + b"\r\nHost:"),
        ):
            with self.subTest(request=request[:64]), self.assertRaises(SystemExit):
                action = "time.sleep(5)"
                if not request.endswith(b"\r\n\r\n"):
                    action = "sock.shutdown(socket.SHUT_WR); time.sleep(5)"
                self.probe(request, action)

    def test_reject_immediate_exit(self):
        with self.assertRaises(SystemExit):
            self.probe(REQUEST, "os._exit(1)")

    def test_total_timeout_even_with_progress(self):
        with self.assertRaisesRegex(SystemExit, "timed out"):
            self.probe(b"G", "while True: time.sleep(0.05); sock.sendall(b'x')", timeout=0.5)

    def test_failed_rebuild_invalidates_only_bootstrap(self):
        root = Path(__file__).resolve().parent
        cargo = self.root / "cargo"
        cargo.write_text("#!/bin/sh\nexit 1\n")
        cargo.chmod(0o700)
        artifact = self.root / "bootstrap"
        other = self.root / "keep"
        other.write_text("untouched")
        for target in ("build-Service", "build-Signup"):
            artifact.symlink_to(other)
            result = subprocess.run(
                ["make", "-C", root / "sam", target, f"ARTIFACTS_DIR={self.root}"],
                env={"PATH": f"{self.root}:/usr/bin:/bin"},
                capture_output=True,
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertFalse(artifact.is_symlink())
            self.assertEqual(other.read_text(), "untouched")
