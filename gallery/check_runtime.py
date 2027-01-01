"""Reject placeholder executables before SAM installs them as bootstrap."""

import re
import select
import socket
import subprocess
import sys
import time


MAX_REQUEST = 8192
WAIT_FOR_RESPONSE = 0.1


def check_request(conn, host, deadline):
    data = bytearray()
    while b"\r\n\r\n" not in data:
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise TimeoutError
        conn.settimeout(remaining)
        chunk = conn.recv(MAX_REQUEST - len(data))
        if not chunk:
            raise ValueError("incomplete or oversized Runtime API request")
        data.extend(chunk)

    request, _, body = data.partition(b"\r\n\r\n")
    line, *headers = request.split(b"\r\n")
    if body or line != b"GET /2018-06-01/runtime/invocation/next HTTP/1.1":
        raise ValueError("unexpected Runtime API request")

    hosts = []
    for header in headers:
        if not re.fullmatch(rb"[!#$%&'*+.^_`|~0-9A-Za-z-]+:[\t -~]*", header):
            raise ValueError("invalid HTTP header")
        name, value = header.split(b":", 1)
        if name.lower() == b"host":
            hosts.append(value.strip())
        if name.lower() in (b"content-length", b"transfer-encoding"):
            raise ValueError("unexpected request framing")
    if hosts != [host.encode("ascii")]:
        raise ValueError("unexpected Runtime API host")


def check_runtime(binary, timeout=10):
    # No inherited credentials, real Runtime API, or invocation payload.
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        env = {
            "AWS_LAMBDA_RUNTIME_API": f"127.0.0.1:{listener.getsockname()[1]}",
            "AWS_LAMBDA_FUNCTION_NAME": "build-check",
            "AWS_LAMBDA_FUNCTION_MEMORY_SIZE": "128",
            "AWS_LAMBDA_FUNCTION_VERSION": "1",
            "AWS_REGION": "us-east-1",
            "AWS_EC2_METADATA_DISABLED": "true",
            "HOME": "/nonexistent",
            "TABLE": "build-check",
        }
        deadline = time.monotonic() + timeout
        with subprocess.Popen([binary], env=env, stdout=subprocess.DEVNULL) as proc:
            try:
                listener.settimeout(max(0, deadline - time.monotonic()))
                conn, _ = listener.accept()
                with conn:
                    check_request(conn, env["AWS_LAMBDA_RUNTIME_API"], deadline)
                    # A polling runtime should wait for the response, not close or exit.
                    if deadline - time.monotonic() < WAIT_FOR_RESPONSE:
                        raise TimeoutError
                    readable, _, _ = select.select([conn], [], [], WAIT_FOR_RESPONSE)
                    if readable or proc.poll() is not None:
                        raise ValueError("runtime did not wait for a response")
            except (socket.timeout, TimeoutError):
                raise SystemExit(f"{binary}: Lambda runtime timed out") from None
            except (OSError, ValueError) as error:
                raise SystemExit(f"{binary}: {error}") from None
            finally:
                proc.kill()


if __name__ == "__main__":
    check_runtime(sys.argv[1])
