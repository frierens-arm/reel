#!/usr/bin/env python3
"""Ask a running QEMU for a screenshot over QMP. Standard library only."""
import json
import socket
import sys
import time


def main() -> int:
    sock_path, out = sys.argv[1], sys.argv[2]
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(10)
    s.connect(sock_path)
    f = s.makefile("rwb", buffering=0)
    f.readline()  # greeting
    for command in ({"execute": "qmp_capabilities"}, {"execute": "screendump", "arguments": {"filename": out, "format": "png"}}):
        f.write((json.dumps(command) + "\n").encode())
        while True:
            line = f.readline()
            if not line:
                return 1
            msg = json.loads(line)
            if "event" in msg:
                continue
            if "error" in msg:
                print(msg["error"], file=sys.stderr)
                return 1
            break
    time.sleep(0.3)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
