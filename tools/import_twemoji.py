"""Rebuild the offline catalog with Python 3.10+ (standard library only)."""

from hashlib import sha256
from io import BytesIO
from pathlib import Path
from struct import pack
import tarfile
from urllib.request import urlopen
from zlib import compress

ASSETS = Path(__file__).resolve().parents[1] / "assets"
TWEMOJI = "https://codeload.github.com/jdecked/twemoji/tar.gz/refs/tags/v17.0.3"
UNICODE = "https://www.unicode.org/Public/17.0.0/emoji/emoji-test.txt"


def fetch(url, checksum):
    with urlopen(url, timeout=60) as response:
        data = response.read()
    if sha256(data).hexdigest() != checksum:
        raise ValueError(f"Unexpected SHA-256 for {url}")
    return data


def key(codepoints):
    return "".join(chr(int(c, 16)) for c in codepoints).replace("\ufe0f", "").encode()


def main():
    source = fetch(TWEMOJI, "a0855654b633045ae2337537e77f1bb4361162f7fcd910e613eaab1d6d9c5fca")
    tests = fetch(UNICODE, "1d8a944f88d7952f7ef7c5167fef3c67995bcae24543949710231b03a201acda")
    artwork = {}
    with tarfile.open(fileobj=BytesIO(source), mode="r:gz") as archive:
        for member in archive:
            if not member.isfile() or not member.name.startswith("twemoji-17.0.3/assets/svg/"):
                continue
            path = Path(member.name)
            if path.suffix != ".svg":
                continue
            name = key(path.stem.split("-"))
            if not 0 < len(name) <= 32 or name in artwork:
                raise ValueError(f"Invalid or duplicate key for {path}")
            artwork[name] = compress(archive.extractfile(member).read(), level=9)
        license_text = archive.extractfile("twemoji-17.0.3/LICENSE-GRAPHICS").read()

    # Check all qualification variants, including flags, keycaps and ZWJ sequences.
    for line in tests.decode().splitlines():
        values = line.split("#", 1)[0].split(";", 1)[0].split()
        if values and key(values) not in artwork:
            raise ValueError(f"Missing artwork for {line}")

    # Sorted, fixed-size entries allow binary search without loading the entire catalog.
    index = bytearray(pack("<I", len(artwork)))
    data = bytearray()
    for name, svg in sorted(artwork.items()):
        index.extend(pack("<32sII", name, len(data), len(svg)))
        data.extend(svg)
    ASSETS.mkdir(exist_ok=True)
    (ASSETS / "twemoji.bin").write_bytes(index + data)
    (ASSETS / "LICENSE-GRAPHICS").write_bytes(license_text)
    print(f"Packed {len(artwork)} SVGs. All Unicode 17 emoji-test cases covered.")


if __name__ == "__main__":
    main()
