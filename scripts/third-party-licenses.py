"""Writes installer/THIRD_PARTY_LICENSES.txt: the libraries that are built into Lively's programs, with their
licence texts. Run it again after Cargo.lock has changed; installer/tests/test_package.py says when.

Most libraries bring their texts along. For the others the text comes from the commit in their repository from
which they were published, so this needs the internet.
"""
import json
import re
import subprocess
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUTPUT = ROOT / "installer/THIRD_PARTY_LICENSES.txt"
PROGRAMS = ("lively-core", "lively-ui", "lively-player-web", "lively-player-media", "lively-cli", "lively-watchdog",
            "lively-screensaver")
RULE = "=" * 100
# Where a library lets us choose, the first of these that it offers.
CHOICES = ("GPL-3.0-only", "MIT", "ISC", "Zlib", "BSD-2-Clause", "BSD-3-Clause", "BSL-1.0", "0BSD", "Apache-2.0")


def linked():
    """{(name, version): folder} of every library in a program for Windows, without those that only build it."""
    found = {}
    for program in PROGRAMS:
        tree = subprocess.run(["cargo", "tree", "--locked", "--package", program, "--edges", "normal,no-proc-macro",
                               "--target", "x86_64-pc-windows-msvc", "--prefix", "none", "--format", "{p}"],
                              cwd=ROOT, check=True, capture_output=True, encoding="utf-8").stdout
        for line in tree.splitlines():
            name, version = line.split()[:2]
            if not name.startswith("lively-"):
                found[name, version.removeprefix("v")] = None
    return found


def chosen(expression):
    """The licences whose texts we need: of every "A OR B" one, of every "A AND B" both."""
    needed = []
    for part in re.split(r"\s+AND\s+(?![^(]*\))", expression.replace("/", " OR ")):
        options = [option.strip(" ()") for option in part.split(" OR ")]
        needed.append(next((choice for choice in CHOICES if choice in options), options[0]))
    return needed


def file_for(licence, names):
    """The file that holds this licence, from the names of a library's licence files."""
    word = licence.split("-")[0].lower().removeprefix("0")
    own = [name for name in names if word in name.lower().replace("boost", "bsl")]
    plain = [name for name in names if re.fullmatch(r"(licen[cs]e|copying)(\.(md|txt))?", name, re.I)]
    return (own or plain or [None])[0]


def fetched(package, folder, licence):
    commit = json.loads((folder / ".cargo_vcs_info.json").read_text())["git"]["sha1"]
    repository = re.match(r"https://github\.com/([^/]+/[^/#]+)", package["repository"])[1].removesuffix(".git")
    word = licence.split("-")[0].upper()
    for name in (f"LICENSE-{word}", f"LICENSE-{word}.txt", f"LICENSES/{licence}.txt", f"LICENSE.{word}", "LICENSE",
                 "LICENSE.md", "LICENSE.txt"):
        try:
            with urllib.request.urlopen(f"https://raw.githubusercontent.com/{repository}/{commit}/{name}") as answer:
                return answer.read().decode()
        except urllib.error.HTTPError as error:
            if error.code != 404:
                raise
    raise SystemExit(f"No text of {licence} for {package['name']} in {repository}")


def main():
    metadata = json.loads(subprocess.run(["cargo", "metadata", "--locked", "--format-version", "1"], cwd=ROOT,
                                         check=True, capture_output=True, encoding="utf-8").stdout)
    packages = {(package["name"], package["version"]): package for package in metadata["packages"]}
    texts = {}
    for key in sorted(linked()):
        package = packages[key]
        folder = Path(package["manifest_path"]).parent
        names = sorted(file.name for file in folder.iterdir()
                       if re.match(r"licen[cs]e|copying|copyright|notice|unlicense", file.name, re.I) and file.is_file())
        found = []
        needed = chosen(package["license"])
        if len(needed) > 1 and names:  # More than one applies, under names of their own.
            found = [(folder / name).read_text(encoding="utf-8", errors="replace") for name in names]
            needed = names = []
        for licence in needed:
            if licence == "GPL-3.0-only":
                continue  # The same as Lively's own, in the file LICENSE.
            name = file_for(licence, names)
            found.append((folder / name).read_text(encoding="utf-8", errors="replace") if name
                         else fetched(package, folder, licence))
        found += [(folder / name).read_text(encoding="utf-8") for name in names if re.match("notice|copyright", name, re.I)]
        for text in found or ["GPL-3.0-only: see the file LICENSE."]:
            text = "\n".join(line.rstrip() for line in text.strip().splitlines())
            texts.setdefault(" ".join(text.split()), (text, []))[1].append(" ".join(key))
    lines = ["Libraries in Lively's programs, and their licences. Written by scripts/third-party-licenses.py.",
             "The native parts are in THIRD_PARTY.md.", ""]
    for text, users in sorted(texts.values(), key=lambda entry: entry[1]):
        users = list(dict.fromkeys(users))
        lines += [RULE, *users, RULE, "", text, ""]
    OUTPUT.write_text("\n".join(lines), encoding="utf-8", newline="\n")
    print(f"{len(linked())} libraries, {len(texts)} texts, {OUTPUT.stat().st_size} bytes")


if __name__ == "__main__":
    main()
