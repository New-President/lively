import hashlib
import json
import os
import shutil
import subprocess
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
NS = {
    "appx": "http://schemas.microsoft.com/appx/manifest/foundation/windows10",
    "uap": "http://schemas.microsoft.com/appx/manifest/uap/windows10",
    "desktop": "http://schemas.microsoft.com/appx/manifest/desktop/windows10",
    "rescap": "http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities",
}


def publisher_id(publisher):
    alphabet = "0123456789abcdefghjkmnpqrstvwxyz"
    digest = hashlib.sha256(publisher.encode("utf-16-le")).digest()
    bits = int.from_bytes(digest[:8], "big") << 1
    return "".join(alphabet[(bits >> shift) & 31] for shift in range(60, -1, -5))


def makeappx_path():
    if tool := shutil.which("makeappx.exe"):
        return tool
    kits = Path(os.environ.get("ProgramFiles(x86)", "")) / "Windows Kits/10/bin"
    tools = list(kits.glob("10.*/x64/makeappx.exe"))
    if tools:
        return max(tools, key=lambda p: tuple(map(int, p.parents[1].name.split("."))))
    return None


class Msix(unittest.TestCase):
    def run_script(self, *args):
        return subprocess.run(
            ["pwsh", "-NoProfile", "-File", str(ROOT / "scripts/package-msix.ps1"), *map(str, args)],
            capture_output=True, text=True, timeout=120,
        )

    def run_sdk(self, makeappx, *args):
        result = subprocess.run(
            [str(makeappx), *map(str, args)], capture_output=True, text=True, timeout=120,
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_store_publisher_id(self):
        manifest = ET.parse(ROOT / "installer/AppxManifest.xml")
        upstream = ET.parse(ROOT / "src/Lively/Lively.UI.WinUI/Package.appxmanifest")
        identity = manifest.find("appx:Identity", NS)
        original_identity = upstream.find("appx:Identity", NS)
        self.assertEqual(identity.attrib["Publisher"], original_identity.attrib["Publisher"])
        self.assertEqual(identity.attrib["Name"], original_identity.attrib["Name"])
        self.assertEqual(publisher_id(identity.attrib["Publisher"]), "97hta09mmv6hy")

    def test_plan_and_refuse_side_by_side_stage(self):
        with tempfile.TemporaryDirectory(prefix="lively-msix-plan-") as temp:
            staging = Path(temp) / "side-by-side"
            target = Path(temp) / "missing" / "plan.msix"
            result = self.run_script("-PackageDirectory", staging, "-OutputPath", target, "-Plan")
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn(r"Build\Lively.exe", result.stdout)
            self.assertFalse(target.parent.exists())
            staging.mkdir()
            (staging / "package.json").write_text(
                json.dumps({"profile": "release", "identity": "Rust"}), encoding="utf-8",
            )
            result = self.run_script("-PackageDirectory", staging, "-OutputPath", target)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("package.ps1 -Identity Upstream", result.stderr)
            self.assertFalse(target.parent.exists())

    def test_pack_and_unpack_release_layout(self):
        makeappx = makeappx_path()
        if not makeappx:
            self.skipTest("Windows SDK MakeAppx is unavailable")
        with tempfile.TemporaryDirectory(prefix="lively-msix-test-") as temp:
            work = Path(temp)
            stage = work / "flat release"
            stage.mkdir()
            contents = (
                "Lively.exe", "Lively.UI.exe", "Lively.Player.Web.exe", "Lively.Player.Media.exe",
                "Lively.Watchdog.exe", "Livelycu.exe", "Lively.scr", "onnxruntime.dll",
                "onnxruntime_providers_shared.dll", "resources/en-US.json", "bundle/wallpapers/0.zip",
                "bundle/themes/0.zip", "plugins/mpv/mpv.exe", "plugins/vlc/vlc.exe",
                "plugins/vlc/libvlc.dll", "plugins/mpv/vcruntime140.dll", "msvcp140.dll",
            )
            for name in contents:
                path = stage / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(name.encode("ascii"))
            (stage / "Lively.identity").write_text("upstream\n", encoding="ascii")
            (stage / "package.json").write_text(
                json.dumps({"profile": "release", "identity": "Upstream", "appLocalCrt": True}),
                encoding="utf-8",
            )
            target = work / "result" / "test.msix"
            args = ("-PackageDirectory", stage, "-OutputPath", target, "-Version", "3.12.0.0")
            result = self.run_script(*args)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertEqual(list(target.parent.iterdir()), [target])
            self.assertEqual({p.relative_to(stage).as_posix() for p in stage.rglob("*") if p.is_file()},
                             set(contents) | {"package.json", "Lively.identity"})
            unpacked = work / "unpacked"
            self.run_sdk(makeappx, "unpack", "/no", "/p", target, "/d", unpacked)

            manifest = ET.parse(unpacked / "AppxManifest.xml")
            identity = manifest.find("appx:Identity", NS).attrib
            self.assertEqual(identity["ProcessorArchitecture"], "x64")
            self.assertEqual(identity["Version"], "3.12.0.0")
            families = manifest.findall("./appx:Dependencies/appx:TargetDeviceFamily", NS)
            self.assertEqual({f.attrib["Name"] for f in families}, {"Windows.Desktop", "Windows.Universal"})
            self.assertEqual({f.attrib["MinVersion"] for f in families}, {"10.0.17763.0"})
            app = manifest.find("./appx:Applications/appx:Application", NS)
            self.assertEqual(app.attrib["Executable"], r"Build\Lively.exe")
            self.assertEqual(app.attrib["EntryPoint"], "Windows.FullTrustApplication")
            self.assertEqual(manifest.find(".//rescap:Capability", NS).attrib["Name"], "runFullTrust")
            extension = app.find("./appx:Extensions/desktop:Extension", NS)
            self.assertEqual(extension.attrib["Category"], "windows.startupTask")
            self.assertEqual(extension.attrib["Executable"], app.attrib["Executable"])
            self.assertEqual(extension.attrib["EntryPoint"], app.attrib["EntryPoint"])
            task = extension.find("desktop:StartupTask", NS)
            self.assertEqual((task.attrib["TaskId"], task.attrib["Enabled"]), ("AppStartup", "false"))
            aumid = f"{identity['Name']}_{publisher_id(identity['Publisher'])}!{app.attrib['Id']}"
            stub = (ROOT / "crates/lively-screensaver/src/lib.rs").read_text(encoding="utf-8")
            self.assertIn(f'APP_USER_MODEL_ID: &str = "{aumid}"', stub)
            self.assertTrue((unpacked / "AppxBlockMap.xml").is_file())
            self.assertFalse((unpacked / "Build/package.json").exists())
            root_files = {
                "Lively.UI.exe", "Lively.scr", "onnxruntime.dll", "onnxruntime_providers_shared.dll",
                "resources/en-US.json", "msvcp140.dll",
            }
            for name in contents:
                path = unpacked / (name if name in root_files else f"Build/{name}")
                self.assertEqual(path.read_bytes(), name.encode("ascii"), name)
            for marker in ("Lively.identity", "Build/Lively.identity"):
                self.assertEqual((unpacked / marker).read_text(encoding="ascii").strip(), "upstream")
            self.assertFalse((unpacked / "Lively.exe").exists(), "root stub must use the MSIX activation path")
            self.assertFalse((unpacked / "Build/Lively.scr").exists(), "stub must not sit next to the core")
            self.assertTrue((unpacked / "Build/msvcp140.dll").is_file())
            for asset in ("StoreLogo", "Square44x44Logo", "Square150x150Logo", "Wide310x150Logo",
                          "SmallTile", "LargeTile", "SplashScreen"):
                self.assertEqual((unpacked / "Assets" / f"{asset}.png").read_bytes()[:8], b"\x89PNG\r\n\x1a\n")
            result = self.run_script(*args)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("Output already exists", result.stderr)
