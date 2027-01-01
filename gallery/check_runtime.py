"""Reject placeholder executables before SAM installs them as bootstrap."""

import socket
import subprocess
import sys


def check_runtime(binary):
    # No inherited credentials, real Runtime API, or invocation payload.
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        listener.settimeout(10)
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
        with subprocess.Popen([binary], env=env, stdout=subprocess.DEVNULL) as proc:
            try:
                conn, _ = listener.accept()
                with conn:
                    conn.settimeout(3)
                    with conn.makefile("rb") as stream:
                        if stream.readline(256).split()[:2] != [
                            b"GET", b"/2018-06-01/runtime/invocation/next"
                        ]:
                            raise SystemExit(f"{binary}: unexpected Runtime API request")
            except TimeoutError:
                raise SystemExit(f"{binary}: Lambda runtime did not start") from None
            finally:
                proc.kill()


if __name__ == "__main__":
    check_runtime(sys.argv[1])
