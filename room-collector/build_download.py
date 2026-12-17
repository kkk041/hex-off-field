"""Build the standalone Windows x64 .cmd for one public HexOffField origin."""

import argparse
import base64
import hashlib
import io
from pathlib import Path
import re
from zipfile import ZIP_DEFLATED, ZipFile

ROOT = Path(__file__).resolve().parent
PYTHON_SHA256 = "52b9775fe08eb7344068fb2ea161482cd78fdccbbe921603271cd60aaaec5964"
SOURCE_FILES = (
    "collector.py", "coordination.py", "local_pairing.py", "history_sync.py", "match_events.py",
    "match_inspection.py", "room_results.py",
)
DOWNLOAD_NAME = "HexOffField-Collector.cmd"
DNS_LABEL = r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?"


def build(origin: str, runtime: Path, output: Path) -> Path:
    local_origin = origin in ("http://127.0.0.1:5173", "http://127.0.0.1:4173")
    https_origin = re.fullmatch(rf"https://{DNS_LABEL}(?:\.{DNS_LABEL})+(?::([1-9][0-9]{{0,4}}))?", origin)
    if not local_origin and (not https_origin or int(https_origin[1] or 443) > 65535):
        raise ValueError("Use the exact HTTPS website origin, or http://127.0.0.1:5173 or http://127.0.0.1:4173 locally.")
    runtime_bytes = runtime.read_bytes()
    if hashlib.sha256(runtime_bytes).hexdigest() != PYTHON_SHA256:
        raise ValueError("Expected the official Python 3.14.11 Windows x64 embeddable ZIP.")

    payload = io.BytesIO(runtime_bytes)
    with ZipFile(payload, "a", compression=ZIP_DEFLATED) as archive:
        for name in SOURCE_FILES:
            archive.write(ROOT / name, name)
    content = payload.getvalue()
    launcher = (ROOT / "launcher.cmd.in").read_text(encoding="ascii")
    launcher = launcher.replace("@ORIGIN@", origin)
    launcher = launcher.replace("@PAYLOAD_SHA256@", hashlib.sha256(content).hexdigest())
    output.mkdir(parents=True, exist_ok=True)
    destination = output / DOWNLOAD_NAME
    destination.write_bytes(launcher.replace("\n", "\r\n").encode("ascii") +
                            base64.encodebytes(content).replace(b"\n", b"\r\n"))
    return destination


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--origin", required=True)
    parser.add_argument("--python-zip", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    print(build(args.origin, args.python_zip, args.output))


if __name__ == "__main__":
    main()
