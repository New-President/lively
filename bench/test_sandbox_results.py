import copy
import json
import pathlib
import shutil
import struct
import tempfile
import unittest
import zlib

from whole_app import (
    Invalid, SANDBOX_METRICS, SANDBOX_ORDER, SANDBOX_SIZES, SANDBOX_STATES, SANDBOX_TIMES,
    add_host_values, better_percent, classify, host_window, machines_compare, report_metric, report_row, results_page,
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
        absent = dict.fromkeys(("diskReadBytesPerSecond", "diskWriteBytesPerSecond", "networkBytes", "powerWatts"), "unavailable in fixture")
        upstream = SANDBOX_ORDER[index - 1] == "upstream"
        exe_names = ["Lively.exe", "Lively.Watchdog.exe" if upstream else "Lively.Player.Media.exe"]
        if name in ("web", "paused", "interface"):
            exe_names.append("msedgewebview2.exe")
        if name in ("video", "pausedVideo"):
            exe_names.append("mpv.exe")
        if name == "interface":
            exe_names.append("Lively.UI.exe")
        rows = [dict(pid=i, name=exe, **{metric: None if metric in absent else 1 for metric in SANDBOX_METRICS})
                for i, exe in enumerate(exe_names, 1)]
        states[name] = dict(elapsed=15.2, samples=15, jobStartProcesses=len(rows), jobEndProcesses=len(rows),
                            jobNewProcesses=0, cpuPercent=len(rows), guestCpuPercent=12.5, dwmCpuPercent=0.5,
                            cpuRemainder=0, unavailable=absent, processes=rows)
    return dict(schema=2, app=SANDBOX_ORDER[index - 1], index=index, smoke=False, error=None,
                startUtc=f"2026-12-22T07:{index * 2:02}:00+00:00",
                endUtc=f"2026-12-22T07:{index * 2 + 1:02}:00+00:00",
                environment=env, fingerprints=dict.fromkeys(("installer", "runtime", "video", "web", "core"), "a" * 64),
                sizes=dict.fromkeys(SANDBOX_SIZES, 2**20) | {"installedPlugins": 2**18},
                times={key: [1, 1.1, 1.2] for key in SANDBOX_TIMES} | {"command": [0.1, 0.2, 0.3]},
                proof=dict(web=frames, interface=copy.deepcopy(frames), paused=dict(frozen=True, before=101, after=101, resumed=126),
                           pausedVideo=dict(frozen=True), libraryCards=["Bench A Animation", "Bench B Video"],
                           video=["1" * 96, "2" * 96], import1="one", import2="two", import3="three"),
                states=states)


def write_solid_png(path: pathlib.Path, width: int, height: int, rgb=(32, 160, 96)):
    """Write a minimal valid RGB PNG without external image libraries."""
    def chunk(kind: bytes, payload: bytes) -> bytes:
        body = kind + payload
        return struct.pack(">I", len(payload)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)

    row = b"\x00" + bytes(rgb) * width
    raw = zlib.compress(row * height, level=1)
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", raw) + chunk(b"IEND", b""))


class SandboxResultsTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.directory = pathlib.Path(temp.name)
        for index, name in enumerate(("web", "paused-a", "paused-b", "video-a", "video-b", "library", "picture")):
            rgb = (29, 115, 147) if name == "picture" else (index, 64, 128)
            write_solid_png(self.directory / f"{name}.png", 160, 90, rgb)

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
        self.assertIn("| Web wallpaper playing · rendered FPS | 60.000 (60.000–60.000)", table)
        self.assertIn("| Video playing · CPU from processor cycles (%)", table)
        self.assertIn("Lively 2.000, WebView2 0.000, mpv 1.000", table)
        self.assertIn("| Idle · Physical disk read B/s | not measured | not measured | not measured |", table)
        runs[2][0]["environment"]["webViewVersion"] = "122.0.0.0"
        with self.assertRaisesRegex(Invalid, "runtime|WebView2"):
            sandbox_compare(runs)
        runs[2][0]["environment"]["webViewVersion"] = runs[0][0]["environment"]["webViewVersion"]
        runs[2][0]["app"] = "upstream"
        with self.assertRaisesRegex(Invalid, "out of order"):
            sandbox_compare(runs)

    def test_smoke_runs_are_checked_but_never_results(self):
        runs = [(sample_run(i), self.directory) for i in (1, 2)]
        for run, _ in runs:
            run["smoke"] = True
            run["environment"].update(seconds=5, repeats=1)
            run["times"] = {key: values[:1] for key, values in run["times"].items()}
        self.assertIn("not results", sandbox_compare(runs, smoke=True))
        with self.assertRaisesRegex(Invalid, "expected a full"):
            validate_sandbox(runs[0][0], self.directory)
        with self.assertRaisesRegex(Invalid, "exactly 6"):
            results_page([run for run, _ in runs], (0, 0), runs)

    def test_rented_computers_are_compared_one_by_one(self):
        for machine in ("1", "2"):
            for index, app in ((1, "upstream"), (2, "rewrite")):
                if (machine, app) == ("2", "rewrite"):
                    continue
                place = self.directory / "all" / machine / app
                place.mkdir(parents=True)
                for picture in self.directory.glob("*.png"):
                    shutil.copy(picture, place)
                run = sample_run(index)
                run["smoke"] = True
                (place / "results.json").write_text(json.dumps(run), encoding="utf-8-sig")
        table = machines_compare(self.directory / "all")
        self.assertIn("Both apps on 1 rented computers", table)
        self.assertIn("| Start, s | 1.100 | 1.100 | 0.0 | 0.0 to 0.0 |", table)
        self.assertIn("- Computer 2, rewrite: FileNotFoundError", table)
        self.assertNotIn("Power", table)

    def test_paused_video_must_stand_still_in_the_rewrite(self):
        run = sample_run(2)
        run["proof"]["pausedVideo"]["frozen"] = False
        with self.assertRaisesRegex(Invalid, "video kept moving"):
            validate_sandbox(run, self.directory)
        validate_sandbox(sample_run() | {"proof": sample_run()["proof"] | {"pausedVideo": {"frozen": False}}}, self.directory)

    def test_only_upstream_has_a_watchdog(self):
        for index, name, reason in ((1, "Lively.exe.old", "missing watchdog"), (2, "Lively.Watchdog.exe", "a watchdog runs")):
            run = sample_run(index)
            run["states"]["web"]["processes"][1]["name"] = name
            with self.assertRaisesRegex(Invalid, reason):
                validate_sandbox(run, self.directory)

    def test_results_page_before_and_after_the_comparison(self):
        runs = [(sample_run(i), self.directory) for i in range(1, 7)]
        page = results_page([runs[0][0], runs[1][0]], (9, 2**21))
        self.assertIn("| CPU, % of the PC: idle | not measured yet | not measured yet | — | not measured yet | not measured yet |", page)
        self.assertIn("offers the other 9:\neach is downloaded when it is asked for, 2.0 MiB if all", page)
        self.assertIn("| Installed files, MiB | 1.0 | 1.0 | 0.0 | 0.8 | 0.2 |", page)
        self.assertIn("| App data after the first start, MiB | 1.0 | 1.0 | 0.0 |", page)
        for run, _ in runs:
            if run["app"] == "rewrite":
                run["states"]["video"]["processes"][-1]["privateMiB"] = 0.25
        page = results_page([runs[0][0], runs[1][0]], (0, 0), runs)
        self.assertNotIn("not measured yet", page)
        self.assertIn("| Empty desktop | no counter | no counter |", page)
        self.assertIn("| Memory, MiB: video playing | 3.0 | 2.2 | 25.0 | 2.0 | 0.2 |", page)
        self.assertIn("| CPU with the Windows compositor, % of the PC: video playing | 3.500 | 3.500 | 0.0 | 2.000 | 1.000 |", page)
        # The time of the command itself is taken off: 1.1 s less 0.2 s.
        self.assertIn("| Switch to a video, s | 0.90 | 0.90 | 0.0 | — | — |", page)

    def test_bursts_of_other_programs_do_not_count_as_power(self):
        window = {"startUtc": "2026-12-22T07:00:00+00:00", "endUtc": "2026-12-22T07:00:20+00:00"}
        rows = [{"utc": f"2026-12-22T07:00:{second:02}+00:00", "watts": "79" if 6 <= second < 13 else "20", "gpuPercent": "1"}
                for second in range(21)]
        self.assertEqual(host_window(rows, "watts", window), 20)

    def test_host_values_leave_out_the_empty_desktop(self):
        def at(second):
            return f"2026-12-22T07:00:{second:02}+00:00"
        run = {"baseline": {"startUtc": at(0), "endUtc": at(5)}, "states": {"web": {"startUtc": at(10), "endUtc": at(15)},
                                                                            "idle": {"startUtc": at(20), "endUtc": at(25)}}}
        rows = [f"{at(second)},{20 if second < 8 else 32}" for second in range(1, 16)]
        (self.directory / "host-power.csv").write_text("utc,watts\n" + "\n".join(rows), encoding="ascii")
        add_host_values(run, self.directory)
        # Power keeps the empty desktop, which gets its own row.
        self.assertEqual((run["baseline"]["pcWatts"], run["states"]["web"]["pcWatts"]), (20, 32))
        # Nothing was recorded then, and there is no file for the GPU.
        self.assertIsNone(run["states"]["idle"]["pcWatts"])
        self.assertIsNone(run["states"]["web"]["vmGpuPercent"])
        self.assertIn("no counter", report_row("GPU", [None], [None], 1))

    def test_a_program_we_do_not_know_counts_as_our_code(self):
        run = sample_run(2)
        run["states"]["idle"]["processes"][-1]["name"] = "surprise.exe"
        self.assertEqual(report_metric(run, "idle", "threads"), (2, 2, 0))

    def test_missing_counter_is_named(self):
        self.assertIn("no counter", report_row("GPU", [1], [None], 1))

    def test_range_and_percent_use_medians(self):
        self.assertIn("| +50.0% |", sandbox_row("Metric", [10, 20, 99], [5, 10, 100]))
        self.assertIn("| -100.0% |", sandbox_row("Metric", [10], [20]))
        self.assertIn("| not measured |", sandbox_row("Metric", [None], [20]))

    def test_names_fall_into_ours_helper_and_parts_we_do_not_control(self):
        expected = {"Lively.exe": "ours", "Lively.Player.Web.exe": "ours", "lively-ui.exe": "ours", "powershell.exe": "helper",
                    "Lively.Player.Media.exe": "ours", "Lively_Player_Media.exe": "ours",
                    "msedgewebview2.exe": "webview2", "MPV.exe": "mpv", "vlc.exe": "vlc", "libvlc_helper.exe": "vlc",
                    "foo.exe": "unknown"}
        for name, group in expected.items():
            with self.subTest(name=name):
                self.assertEqual(classify(name), group)

    def test_percent_better(self):
        self.assertEqual(better_percent(10, 1), 90)
        self.assertEqual(better_percent(10, 0), 100)
        self.assertEqual(better_percent(10, 10), 0)
        self.assertEqual(better_percent(10, 15), -50)

    def test_undefined_is_none_not_a_made_up_number(self):
        for original, rewrite in ((0, 1), (None, 1), (10, None), (-1, 1), (10, -1), ("a", 1)):
            with self.subTest(original=original, rewrite=rewrite):
                self.assertIsNone(better_percent(original, rewrite))

    def test_picture_state_is_optional_and_validated_when_present(self):
        runs = [(sample_run(i), self.directory) for i in range(1, 7)]
        table_with = sandbox_compare(runs)
        self.assertIn("Picture wallpaper · CPU from processor cycles (%)", table_with)

        legacy_runs = [(copy.deepcopy(r), d) for r, d in runs]
        for run, _ in legacy_runs:
            del run["states"]["picture"]
        table_without = sandbox_compare(legacy_runs)
        self.assertNotIn("Picture wallpaper", table_without)
        report_without = results_page((legacy_runs[0][0], legacy_runs[1][0]), (10, 1024), legacy_runs)
        self.assertNotIn("picture wallpaper", report_without)

    def test_picture_validator_rejects_wrong_image_and_accepts_expected_rgb(self):
        run = sample_run(2)
        run["proof"]["picture"] = {"beforeMatches": 70, "afterMatches": 70, "totalSamples": 70, "targetRgb": [29, 115, 147]}
        validate_sandbox(run, self.directory)

        # Wrong desktop background (e.g. default Windows wallpaper or black screen) must fail.
        for bad_rgb in ((240, 229, 235), (0, 0, 0), (0, 59, 93)):
            write_solid_png(self.directory / "picture.png", 160, 90, bad_rgb)
            with self.assertRaisesRegex(Invalid, "picture screenshot does not show expected wallpaper"):
                validate_sandbox(run, self.directory)

        # Restore valid image, but fail if pre/post measurement proof shows disappearance.
        write_solid_png(self.directory / "picture.png", 160, 90, (29, 115, 147))
        run["proof"]["picture"]["afterMatches"] = 12
        with self.assertRaisesRegex(Invalid, "not visibly applied"):
            validate_sandbox(run, self.directory)


if __name__ == "__main__":
    unittest.main()
