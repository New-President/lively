#!/usr/bin/env python3
"""Split upstream's bundled wallpapers into the few that ship and the packs that are downloaded.

    python scripts/build-wallpaper-packs.py <upstream Bundle/wallpapers> <output> <download address>

<output>/bundle gets 0.zip and download.json, for the package's `bundle/wallpapers`;
<output>/packs gets the files to publish at the address. The same input gives the same bytes.
"""

import hashlib
import json
import sys
import zipfile
from pathlib import Path

# Shipped, so that there is something to show without a connection: under 1 MB together.
SHIPPED = {"iqdvd4pt.jyo", "nps35xrp.5eh", "xn0quq52.bq2"}  # Triangles & Light, Medusae, Matrix Rain


def read(archive: Path) -> dict[str, bytes]:
    with zipfile.ZipFile(archive) as source:
        return {
            # Upstream's Rain contains a second copy of itself.
            entry.filename.replace("\\", "/"): source.read(entry)
            for entry in source.infolist()
            if not entry.is_dir() and not entry.filename.lower().endswith(".zip")
        }


def write(path: Path, files: dict[str, bytes]) -> bytes:
    path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(path, "x", zipfile.ZIP_DEFLATED, compresslevel=9) as target:
        for name in sorted(files):
            entry = zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0))
            entry.compress_type = zipfile.ZIP_DEFLATED
            target.writestr(entry, files[name])
    return path.read_bytes()


def main() -> None:
    source, output, address = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3].rstrip("/")
    bundles = {int(path.stem): read(path) for path in source.glob("*.zip")}
    first = bundles.pop(0)
    folder = lambda name: name.split("/", 1)[0]
    write(output / "bundle/0.zip", {n: d for n, d in first.items() if folder(n) in SHIPPED})
    # Pack 1 also has the rest of 0. Who comes from upstream has them all and downloads nothing.
    bundles[1] |= {n: d for n, d in first.items() if folder(n) not in SHIPPED}
    packs = []
    for version, files in sorted(bundles.items()):
        data = write(output / f"packs/{version}.zip", files)
        packs.append(
            {
                "version": version,
                "url": f"{address}/{version}.zip",
                "size": len(data),
                "sha256": hashlib.sha256(data).hexdigest(),
            }
        )
    text = json.dumps({"packs": packs}, indent=2) + "\n"
    (output / "bundle/download.json").write_text(text, encoding="utf-8", newline="\n")


main()
