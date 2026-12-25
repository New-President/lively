"""The parts of `.github/workflows/ci.yml` that need more than one command.

The CI shares the tests of the workspace out between several computers. `group_of` puts every
target into one group, and `run --part` divides a group again: all of its computers make the same
list of its tests, and each takes every second, third, ... of them. So no test falls between two
computers. The tests of one program run together in one process and one program runs after the
other, as with `cargo test`.

    python scripts/ci.py build parity
    python scripts/ci.py run parity --part 1/2
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = ROOT / "target"
MESSAGES = TARGET / "ci-programs.json"
REGISTRY = Path(os.environ.get("CARGO_HOME") or Path.home() / ".cargo") / "registry"
GROUPS = ("units", "window", "interface-1", "interface-2", "parity", "media", "core", "examples")
# The programs of the workspace are built from everything else in the repository.
NOT_BUILT = ("docs", "bench", "installer", "scripts", "CONTRIBUTING.md", "PRIVACY.md", "README.md")
# The slowest program takes one minute.
LIMIT = 300
FINISHED = re.compile(rb"^test (\S+)(?: - should panic)? \.\.\. ", re.M)
RESULT = re.compile(rb"^test result: \w+\. (\d+) passed; \d+ failed; (\d+) ignored", re.M)


def group_of(package, kind, name):
    """The group that builds and runs a target. A new target needs nothing here."""
    if kind == "lib":
        return "units"
    if package == "lively-ui":
        # Its program and each of its examples take a minute to compile, and every integration
        # test needs the program.
        if kind == "bin":
            return "window"
        if kind == "test":
            # In two halves by the alphabet. The core has a test named screensaver too, and cargo
            # chooses tests by name only, so both are in the smaller half.
            return "interface-1" if name < "imports" or name == "screensaver" else "interface-2"
    if kind == "example":
        # Tests of the core start its examples.
        return "core" if package == "lively-core" else "examples"
    if (package, name) == ("lively-core", "screensaver"):
        return "interface-1"
    if (package, name) == ("lively-player-web", "parity"):
        return "parity"
    if package in ("lively-player-media", "lively-player-web", "lively-ml", "lively-sysinfo"):
        return "media"
    return "core"


def targets(group):
    """Package, kind and name of all targets of a group that `cargo test` builds."""
    command = ["cargo", "metadata", "--no-deps", "--locked", "--format-version", "1"]
    metadata = subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE, check=True).stdout
    found = set()
    for package in json.loads(metadata)["packages"]:
        for target in package["targets"]:
            kind = target["kind"][0]
            if kind == "custom-build" or not (target["test"] or kind == "example"):
                continue
            kind = kind if kind in ("bin", "test", "example") else "lib"
            if group_of(package["name"], kind, target["name"]) == group:
                found.add((package["name"], kind, target["name"]))
    if not found:
        sys.exit(f"nothing is in the group {group}")
    return found


def cargo(arguments, messages=None):
    """Runs cargo with what the cache holds."""
    # The key of the cache covers the content of these files. Cargo looks at their dates.
    for file in (ROOT / "third_party").rglob("*"):
        os.utime(file, (1_600_000_000, 1_600_000_000))
    print("cargo", " ".join(arguments), flush=True)

    def attempt():
        others = False
        run = subprocess.Popen(
            ["cargo", *arguments], cwd=ROOT, stdout=messages, stderr=subprocess.PIPE
        )
        for line in run.stderr:
            sys.stderr.buffer.write(line)
            sys.stderr.flush()
            others |= bool(re.search(rb"could not compile `(?!lively)|failed to (parse|download)", line))
        return run.wait(), others

    code, others = attempt()
    if code and others and (REGISTRY / "src").exists():
        # Something other than our code is wrong, perhaps the sources that `forget` has thinned
        # out: a crate was built again although the cache had it. Cargo unpacks them again.
        print("Once more with the whole sources", flush=True)
        shutil.rmtree(REGISTRY / "src")
        if messages:
            messages.seek(0)
            messages.truncate()
        code, _ = attempt()
    return code


def build(group):
    """Builds the programs of a group and notes what cargo says about them."""
    tests, examples = set(), set()
    for _, kind, name in targets(group):
        if kind == "example":
            examples.add(f"--example={name}")
        else:
            tests.add("--lib" if kind == "lib" else f"--{kind}={name}")
    # Always the whole workspace: for a part of it the crates would get other features.
    # With one job for each processor, cargo starts the program of the interface after many small
    # tests, but it takes longer than all of them.
    everything = ["--workspace", "--locked", "--jobs=8"]
    code = 0
    if tests:
        TARGET.mkdir(exist_ok=True)
        with open(MESSAGES, "w+b") as messages:
            code = cargo(
                ["test", *everything, "--no-run", "--message-format=json-render-diagnostics"]
                + sorted(tests),
                messages,
            )
    if examples:
        code = cargo(["build", *everything, *sorted(examples)]) or code
    return code


def programs(group):
    """The test programs that were built: name, path and the folder they run in."""
    found = {}
    for line in MESSAGES.read_text(encoding="utf-8").splitlines():
        message = json.loads(line)
        if message["reason"] == "compiler-artifact" and message["profile"]["test"]:
            folder = Path(message["manifest_path"]).parent
            kind = message["target"]["kind"][0]
            kind = kind if kind in ("bin", "test", "example") else "lib"
            found[(folder.name, kind, message["target"]["name"])] = (message["executable"], folder)
    wanted = {target for target in targets(group) if target[1] != "example"}
    if missing := wanted - found.keys():
        sys.exit(f"not built: {sorted(missing)}")
    return {" ".join(target): found[target] for target in sorted(wanted)}


def tests_of(program, folder):
    """The names of the tests, or one empty name for a program without the usual test harness."""
    listed = subprocess.run(
        [program, "--list", "--format", "terse"], cwd=folder, stdout=subprocess.PIPE, check=True
    )
    names = [line.strip() for line in listed.stdout.decode().splitlines()]
    return [name.removesuffix(": test") for name in names if name.endswith(": test")] or [""]


def run(group, part, count):
    found = programs(group)
    tests = {name: tests_of(*program) for name, program in found.items()}
    mine = [(name, test) for name in tests for test in tests[name]][part - 1 :: count]
    failed = []
    passed = ignored = 0
    for name in dict.fromkeys(name for name, _ in mine):
        program, folder = found[name]
        names = [test for other, test in mine if other == name]
        print(f"\n{name}: {len(names)} of {len(tests[name])}", flush=True)
        started = time.monotonic()
        running = subprocess.Popen(
            [program] if names == tests[name] else [program, "--exact", *names],
            cwd=folder,
            env={**os.environ, "CARGO_MANIFEST_DIR": str(folder)},
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
        )
        lines = []

        def show():
            for line in running.stdout:
                lines.append(line)
                sys.stdout.buffer.write(line)
                sys.stdout.flush()

        # Something that a test has started may live longer than the program and keep its output
        # open, so the end of the output is no sign for the end of the program.
        reader = threading.Thread(target=show, daemon=True)
        reader.start()
        try:
            code = running.wait(LIMIT)
        except subprocess.TimeoutExpired:
            code = None
            running.kill()
        reader.join(5)
        print(f"{name}: {time.monotonic() - started:.1f} s", flush=True)
        ran = 0
        for good, skipped in (map(int, result) for result in RESULT.findall(b"".join(lines))):
            ran = good + skipped
            passed += good
            ignored += skipped
        if code is None:
            ended = {test.decode() for test in FINISHED.findall(b"".join(lines))}
            failed.append(f"{name}: stopped after {LIMIT} s without {sorted(set(names) - ended)}")
        elif code:
            failed.append(f"{name}: exit code {code & 0xFFFFFFFF:#x}")
        elif names != [""] and ran != len(names):
            failed.append(f"{name}: {ran} tests ran instead of {len(names)}")
    print(f"\n{group}, part {part} of {count}: {passed} passed, {ignored} ignored", flush=True)
    if failed:
        sys.exit("Failed:\n" + "\n".join(failed))


def inputs():
    """A hash of all files that the programs are built from, and of how they are built."""
    listed = subprocess.run(
        ["git", "ls-tree", "-r", "HEAD"], cwd=ROOT, stdout=subprocess.PIPE, check=True
    )
    files = hashlib.sha256()
    for line in listed.stdout.splitlines(keepends=True):
        path = line.decode().rstrip().split("\t")[1]
        if path.split("/")[0] not in NOT_BUILT or path == "scripts/ci.py":
            files.update(line)
    return files.hexdigest()


def pack():
    """The files that `run` needs in the place of a build."""
    build = TARGET / "debug" / "build"
    for notes in build.glob("lively-*/**/*.d"):
        for path in re.findall(r"(?:[^\s\\]|\\.)+", notes.read_text(encoding="utf-8")):
            path = Path(path.replace("\\ ", " ").rstrip(":"))
            if path.is_relative_to(ROOT) and path.relative_to(ROOT).parts[0] in NOT_BUILT:
                sys.exit(f"{path} is a part of a program, so it does not belong in NOT_BUILT")
    files = {MESSAGES} if MESSAGES.exists() else set()
    # The programs, and what build scripts have written: a test reads the generated interface.
    files.update((TARGET / "debug").glob("*.exe"), (TARGET / "debug" / "examples").glob("*.exe"))
    for path in build.glob("lively-*/**/*"):
        if path.is_file() and (path.suffix == ".exe" or "out" in path.parts):
            if path.suffix not in (".rlib", ".rmeta", ".pdb", ".d", ".lib", ".exp"):
                if not re.match("build[-_]script", path.name):
                    files.add(path)
    # tar takes a \r for a part of the name.
    sys.stdout.reconfigure(newline="\n")
    print("\n".join(sorted(path.relative_to(ROOT).as_posix() for path in files)))


def forget():
    """Deletes what the cache should not hold."""
    # What every push changes
    for path in (TARGET / "debug" / "build").glob("lively-*"):
        shutil.rmtree(path)
    for path in [*TARGET.glob("*"), *(TARGET / "debug").glob("*")]:
        if path.is_file() and path.name not in ("CACHEDIR.TAG", ".rustc_info.json"):
            path.unlink()
    for name in ("examples", "incremental"):
        shutil.rmtree(TARGET / "debug" / name, ignore_errors=True)
    # Unpacking 20,000 source files takes longer than anything else in the cache. Of a crate that
    # is built, cargo reads only the manifest, looks whether the main files are there, and at the
    # files that a build script watches.
    for package in (REGISTRY / "src").glob("*/*"):
        manifest = (package / "Cargo.toml").read_text(encoding="utf-8")
        if (package / "build.rs").exists() or re.search(r'^build = "', manifest, re.M):
            continue
        keep = {"Cargo.toml", ".cargo-ok", "src/lib.rs", "src/main.rs"}
        keep.update(re.findall(r'^path = "(?:\./)?(.*)"', manifest, re.M))
        for path in package.rglob("*"):
            if path.is_file() and path.relative_to(package).as_posix() not in keep:
                path.unlink()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    actions.add_parser("cargo").add_argument("arguments", nargs=argparse.REMAINDER)
    actions.add_parser("build").add_argument("group", choices=GROUPS)
    running = actions.add_parser("run")
    running.add_argument("group", choices=GROUPS)
    running.add_argument("--part", default="1/1")
    actions.add_parser("inputs")
    actions.add_parser("pack")
    actions.add_parser("forget")
    options = parser.parse_args()
    if options.action == "cargo":
        sys.exit(cargo(options.arguments))
    if options.action == "build":
        sys.exit(build(options.group))
    if options.action == "inputs":
        print(inputs())
        return
    if options.action == "pack":
        pack()
        return
    if options.action == "forget":
        forget()
        return
    part, count = map(int, options.part.split("/"))
    if not 1 <= part <= count:
        parser.error("there is no such part")
    run(options.group, part, count)


if __name__ == "__main__":
    main()
