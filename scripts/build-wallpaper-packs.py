#!/usr/bin/env python3
"""Split upstream's bundled wallpapers into the few that ship and those that are downloaded.

    python scripts/build-wallpaper-packs.py <upstream Bundle/wallpapers> <output> <download address>

<output>/bundle gets 0.zip, download.json and a small picture of each other wallpaper, for the
package's `bundle/wallpapers`; <output>/packs gets one file for each of those wallpapers, to
publish at the address. Needs Pillow. The same input and Pillow give the same bytes.
"""

import hashlib
import io
import json
import sys
import zipfile
from pathlib import Path

from PIL import Image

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


def picture(data: bytes) -> bytes:
    """The wallpaper's own picture, only as large as a tile of the library shows it."""
    with Image.open(io.BytesIO(data)) as image:
        image = image.convert("RGB")
        image.thumbnail((480, 270), Image.Resampling.LANCZOS)
        small = io.BytesIO()
        image.save(small, "JPEG", quality=80, optimize=True, progressive=False)
    return min(small.getvalue(), data, key=len)


def main() -> None:
    source, output, address = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3].rstrip("/")
    wallpapers: dict[str, tuple[int, dict[str, bytes]]] = {}
    for path in sorted(source.glob("*.zip"), key=lambda path: int(path.stem)):
        for name, data in read(path).items():
            folder = name.split("/", 1)[0]
            wallpapers.setdefault(folder, (int(path.stem), {}))[1][name] = data
    shipped = [files for folder, (_, files) in wallpapers.items() if folder in SHIPPED]
    write(output / "bundle/0.zip", {name: data for files in shipped for name, data in files.items()})
    listed = []
    for folder, (version, files) in wallpapers.items():
        if folder in SHIPPED:
            continue
        info = json.loads(files[f"{folder}/LivelyInfo.json"].decode("utf-8-sig"))
        data = write(output / f"packs/{folder}.zip", files)
        (output / f"bundle/{folder}.jpg").write_bytes(picture(files[f"{folder}/{info['Thumbnail']}"]))
        listed.append(
            {
                "folder": folder,
                # Who has only the shipped ones has bundle 0.
                "version": max(version, 1),
                "title": info["Title"],
                "author": info["Author"] or "",
                "description": info["Desc"] or "",
                "website": info["Contact"] or "",
                "type": info["Type"],
                "url": f"{address}/{folder}.zip",
                "size": len(data),
                "sha256": hashlib.sha256(data).hexdigest(),
            }
        )
    listed.sort(key=lambda wallpaper: wallpaper["title"])
    text = json.dumps({"wallpapers": listed}, indent=1, ensure_ascii=False) + "\n"
    (output / "bundle/download.json").write_text(text, encoding="utf-8", newline="\n")


main()
