import copy
import pathlib
import tempfile
import unittest

from isolated import write_solid_png
from whole_app import (
    Invalid, SANDBOX_METRICS, SANDBOX_ORDER, SANDBOX_SIZES, SANDBOX_STATES, SANDBOX_TIMES,
    sandbox_compare, sandbox_frame_rate, sandbox_row, validate_sandbox,
)


def sample_run(index=1):
    env = {"width": 160, "height": 90, "logicalProcessors": 12, "seconds": 15,
           "repeats": 3, "webViewVersion": "123.0.0.0", "osBuild": "10.0.28000.0",
           "webViewBinary": "a" * 64, "webViewSource": "Sandbox image"}
    frames = [dict(width=160, height=90, frames=20, ms=1000, systemUpdates=1),
              dict(width=160, height=90, frames=920, ms=16000, systemUpdates=16)]
    states = {}
    for name in SANDBOX_STATES:
        absent = dict.fromkeys(("diskReadBytesPerSecond", "diskWriteBytesPerSecond", "powerWatts"), "unavailable in fixture")
        exe_names = ["Lively.exe", "Lively.Watchdog.exe"]
        if name in ("web", "paused", "interface"):
            exe_names.append("msedgewebview2.exe")
        if name == "video":
            exe_names.append("mpv.exe")
        if name == "interface":
            exe_names.append("Lively.UI.exe")
        rows = [dict(pid=i, name=exe, **{metric: None if metric in absent else 1 for metric in SANDBOX_METRICS})
                for i, exe in enumerate(exe_names, 1)]
        states[name] = dict(elapsed=15.2, samples=15, jobStartProcesses=len(rows), jobEndProcesses=len(rows),
                            jobNewProcesses=0, cpuPercent=len(rows), guestCpuPercent=12.5,
                            cpuRemainder=0, unavailable=absent, processes=rows)
    return dict(schema=1, app=SANDBOX_ORDER[index - 1], index=index, smoke=False, error=None,
                startUtc=f"2026-12-22T07:{index * 2:02}:00+00:00",
                endUtc=f"2026-12-22T07:{index * 2 + 1:02}:00+00:00",
                environment=env, fingerprints=dict.fromkeys(("installer", "runtime", "video", "web", "core"), "a" * 64),
                sizes=dict.fromkeys(SANDBOX_SIZES, 2**20), times={key: [1, 1.1, 1.2] for key in SANDBOX_TIMES},
                proof=dict(web=frames, interface=copy.deepcopy(frames), paused=dict(frozen=True, before=101, after=101, resumed=126),
                           libraryCards=["Bench A Animation", "Bench B Video"],
                           video=["1" * 96, "2" * 96], import1="one", import2="two", import3="three"),
                states=states)


class SandboxResultsTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.directory = pathlib.Path(temp.name)
        for index, name in enumerate(("web", "paused-a", "paused-b", "video-a", "video-b", "library")):
            write_solid_png(self.directory / f"{name}.png", 160, 90, (index, 64, 128))

    def test_valid_run_and_frame_rate(self):
        run = sample_run()
        self.assertEqual(validate_sandbox(run, self.directory), {"web": 60.0, "interface": 60.0})

    def test_paused_and_render_dimensions_are_checked(self):
        run = sample_run()
        run["proof"]["paused"]["after"] += 1
        with self.assertRaisesRegex(Invalid, "contradicts"):
            validate_sandbox(run, self.directory)
        run["proof"]["paused"]["frozen"] = False
        validate_sandbox(run, self.directory)
        run = sample_run(2)
        run["proof"]["paused"].update(frozen=False, after=102)
        with self.assertRaisesRegex(Invalid, "paused counter changed"):
            validate_sandbox(run, self.directory)
        web = sample_run()["proof"]["web"]
        web[0]["width"] = 80
        with self.assertRaisesRegex(Invalid, "canvas differs"):
            sandbox_frame_rate(*web, run["environment"], "web")

    def test_rejects_missing_measurement_and_unreconciled_cpu(self):
        run = sample_run()
        run["states"]["web"]["unavailable"]["commitMiB"] = "provider error"
        with self.assertRaisesRegex(Invalid, "required counters"):
            validate_sandbox(run, self.directory)
        run = sample_run()
        run["states"]["web"]["cpuPercent"] += 1
        with self.assertRaisesRegex(Invalid, "reconciliation"):
            validate_sandbox(run, self.directory)

    def test_rejects_missing_screenshots(self):
        (self.directory / "video-b.png").unlink()
        with self.assertRaises(FileNotFoundError):
            validate_sandbox(sample_run(), self.directory)

    def test_comparison_enforces_runtime_and_run_order(self):
        runs = [(sample_run(i), self.directory) for i in range(1, 7)]
        table = sandbox_compare(list(reversed(runs)))
        self.assertIn("| Web · rendered FPS | 60.000 (60.000–60.000)", table)
        self.assertIn("| Video · CPU (%)", table)
        self.assertIn("Lively 2.000, WebView2 0.000, mpv 1.000", table)
        self.assertIn("| Idle · Disk read B/s | not measured | not measured | not measured |", table)
        runs[2][0]["environment"]["webViewVersion"] = "122.0.0.0"
        with self.assertRaisesRegex(Invalid, "runtime|WebView2"):
            sandbox_compare(runs)
        runs[2][0]["environment"]["webViewVersion"] = runs[0][0]["environment"]["webViewVersion"]
        runs[2][0]["app"] = "upstream"
        with self.assertRaisesRegex(Invalid, "out of order"):
            sandbox_compare(runs)

    def test_range_and_percent_use_medians(self):
        self.assertIn("| +50.0% |", sandbox_row("Metric", [10, 20, 99], [5, 10, 100]))
        self.assertIn("| -100.0% |", sandbox_row("Metric", [10], [20]))
        self.assertIn("| not measured |", sandbox_row("Metric", [None], [20]))


if __name__ == "__main__":
    unittest.main()
