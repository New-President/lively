"""Checks for the isolated runner that need no running app."""
import json
import pathlib
import sys
import tempfile
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import isolated as subject


def fake_env(local):
    return {"LOCALAPPDATA": str(local), "ProgramFiles": str(local / "pf")}


class Safety(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.local = pathlib.Path(self.temp.name) / "Local"
        self.roots = subject.protected_roots(fake_env(self.local))

    def tearDown(self):
        self.temp.cleanup()

    def test_installed_data_packages_and_installs_are_protected(self):
        for rel in ("Lively Wallpaper", "Lively Wallpaper/Library/wallpapers/x", "Lively Wallpaper Rust",
                    "Packages/Lively.Wallpaper_abc/LocalCache", "Programs/Lively Wallpaper", "pf/Lively Wallpaper/Lively.exe"):
            with self.subTest(rel=rel), self.assertRaises(subject.Unsafe):
                subject.refuse_protected(self.local / rel, "path", self.roots)

    def test_a_sibling_with_the_same_prefix_is_not_protected(self):
        subject.refuse_protected(self.local / "Lively Wallpaper Tools", "path", self.roots)
        subject.refuse_protected(pathlib.Path(self.temp.name) / "build", "path", self.roots)

    def test_build_folder_inside_an_install_is_refused_and_a_missing_player_too(self):
        installed = self.local / "Lively Wallpaper"
        installed.mkdir(parents=True)
        (installed / "Lively.exe").write_bytes(b"x")
        with self.assertRaises(subject.Unsafe):
            subject.resolve_binaries(installed, self.roots)
        build = pathlib.Path(self.temp.name) / "build"
        build.mkdir()
        (build / "Lively.exe").write_bytes(b"x")
        with self.assertRaisesRegex(subject.Unsafe, "web player"):
            subject.resolve_binaries(build, self.roots)
        (build / "Lively.Player.Web.exe").write_bytes(b"x")
        found = subject.resolve_binaries(build, self.roots)
        self.assertEqual(found["player"].name, "Lively.Player.Web.exe")
        self.assertIsNone(found["ui"])

    def test_only_our_own_folder_below_temp_may_be_deleted(self):
        root = pathlib.Path(self.temp.name)
        self.assertTrue(subject.safe_to_delete(root / "LivelyRust.Isolated.abc", root))
        for other in (root / "Other", root / "LivelyRust.Isolated.abc" / "inner", root.parent / "LivelyRust.Isolated.abc", root):
            with self.subTest(other=str(other.name)):
                self.assertFalse(subject.safe_to_delete(other, root))


class Commands(unittest.TestCase):
    def test_core_is_always_private(self):
        args = subject.core_arguments("D", r"\\.\pipe\p", "d.json")
        self.assertEqual(args[0], "--no-desktop")
        for flag, value in (("--data-dir", "D"), ("--ipc-pipe", r"\\.\pipe\p"), ("--virtual-displays", "d.json")):
            self.assertEqual(args[args.index(flag) + 1], value)

    def test_forwarded_words_carry_the_private_pipe_and_data(self):
        args = subject.forward_arguments("D", "P", subject.command_words("set", file="F", monitor=2))
        self.assertEqual(args, ["--no-desktop", "--data-dir", "D", "--ipc-pipe", "P", "setwp", "--file", "F", "--monitor", "2"])
        self.assertEqual(subject.command_words("pause"), ["app", "--play", "false"])
        self.assertEqual(subject.command_words("shutdown"), ["app", "--shutdown", "true"])

    def test_pipes_are_unique_and_never_the_default_name(self):
        a, b = subject.new_pipe(), subject.new_pipe()
        self.assertNotEqual(a, b)
        self.assertNotIn("Grpc_LIVELY", a)

    def test_environment_drops_lively_variables_and_points_at_our_binaries(self):
        env = subject.child_environment({"player": "p.exe", "media": "m.exe", "watchdog": None, "ui": "u.exe"},
                                        {"LIVELY_DATA_DIR": "real", "lively_x": "1", "PATH": "x"})
        self.assertEqual(env, {"PATH": "x", "LIVELY_WEB_PLAYER": "p.exe", "LIVELY_MEDIA_PLAYER": "m.exe", "LIVELY_UI": "u.exe"})

    def test_populate_library_and_import_source_create_valid_fixtures(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            wallpapers = root / "Library" / "wallpapers"
            wallpapers.mkdir(parents=True)
            self.assertEqual(subject.populate_library(wallpapers, 5), 5)
            for i in range(1, 6):
                folder = wallpapers / f"lib-{i:03d}"
                info = json.loads((folder / "LivelyInfo.json").read_text(encoding="utf-8"))
                self.assertEqual(info["Type"], 1)
                self.assertTrue((folder / info["FileName"]).is_file())
                thumb = (folder / info["Thumbnail"]).read_bytes()
                self.assertTrue(thumb.startswith(b"\x89PNG\r\n\x1a\n"))
            source = subject.prepare_import_source(root)
            self.assertTrue(source.is_file())
            self.assertTrue(source.read_bytes().startswith(b"\x89PNG\r\n\x1a\n"))
            with self.assertRaises(subject.Unsafe):
                subject.populate_library(wallpapers, -1)

    def test_timed_import_calls_real_setwp_and_verifies_wptmp_entry(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            run = object.__new__(subject.Run)
            run.library_root = root / "Library"
            run.import_source = subject.prepare_import_source(root)
            calls = []

            def fake_send(words, timeout=30):
                calls.append(words)
                if words[0] == "setwp":
                    dest = run.library_root / "SaveData" / "wptmp" / "imported-1"
                    dest.mkdir(parents=True)
                    (dest / "LivelyInfo.json").write_text("{}", encoding="utf-8")
                return 0.42

            run.send = fake_send
            elapsed, created = subject.Run.timed_import(run)
            self.assertEqual(elapsed, 0.42)
            self.assertEqual(created, 1)
            self.assertEqual(calls[0], ["setwp", "--file", str(run.import_source)])
            self.assertEqual(calls[1], ["closewp", "--monitor", "-1"])

            # Without a created LivelyInfo.json folder in wptmp, timed_import refuses to pass.
            run.send = lambda words, timeout=30: 0.1
            with self.assertRaisesRegex(RuntimeError, "SaveData/wptmp"):
                subject.Run.timed_import(run)

    def test_settings_never_register_startup_or_tray_and_never_pause_for_the_user(self):
        settings = subject.settings_json("L", "duplicate")
        self.assertFalse(settings["Startup"])
        self.assertFalse(settings["SysTrayIcon"])
        self.assertFalse(settings["IsFirstRun"])
        self.assertEqual(settings["PicturePlayer"], 3)
        self.assertEqual(settings["WallpaperArrangement"], 2)
        self.assertTrue(all(settings[k] == 1 for k in ("AppFocusPause", "AppFullscreenPause", "BatteryPause")))

    def test_two_displays_side_by_side(self):
        shown = subject.display_json(2, 1920, 1080, (0, 0))
        self.assertEqual([d["Bounds"] for d in shown], ["0, 0, 1920, 1080", "1920, 0, 1920, 1080"])
        self.assertEqual([d["IsPrimary"] for d in shown], [True, False])
        json.dumps(shown)

    def test_measurement_command_allows_changes_and_names_one_pid(self):
        args = subject.measure_arguments(42, 60, 12, "out.json", "x")
        self.assertIn("-AllowTreeChanges", args)
        self.assertEqual(args[args.index("-RootProcessId") + 1], "42")

    def test_sample_count_is_bounded(self):
        self.assertEqual(subject.sample_count(60), 12)
        self.assertEqual(subject.sample_count(10), 2)
        self.assertEqual(subject.sample_count(3), 2)


def proc(pid, ppid, name, created):
    return {"pid": pid, "ppid": ppid, "name": name, "created": created}


class Trees(unittest.TestCase):
    def test_only_the_core_tree_is_taken_and_a_reused_parent_id_is_ignored(self):
        processes = [proc(1, 0, "System", 1), proc(10, 1, "Lively.exe", 100), proc(11, 10, "lively-player-web.exe", 110),
                     proc(12, 11, "msedgewebview2.exe", 120), proc(13, 12, "msedgewebview2.exe", 121),
                     proc(20, 1, "Lively.exe", 90),                        # user's own, another tree
                     proc(21, 20, "msedgewebview2.exe", 95),
                     proc(30, 10, "reused.exe", 50)]                        # older than its claimed parent
        self.assertEqual(sorted(p["pid"] for p in subject.descendants(processes, 10)), [10, 11, 12, 13])
        self.assertEqual(subject.descendants(processes, 999), [])

    def test_names_fall_into_ours_helper_and_parts_we_do_not_control(self):
        expected = {"Lively.exe": "ours", "Lively.Player.Web.exe": "ours", "lively-ui.exe": "ours", "powershell.exe": "helper",
                    "Lively.Player.Media.exe": "ours", "Lively_Player_Media.exe": "ours",
                    "msedgewebview2.exe": "webview2", "MPV.exe": "mpv", "vlc.exe": "vlc", "libvlc_helper.exe": "vlc",
                    "foo.exe": "unknown"}
        for name, group in expected.items():
            with self.subTest(name=name):
                self.assertEqual(subject.classify(name), group)

    def test_split_adds_up_and_separates_our_code(self):
        rows = [{"name": "Lively.exe", "cpuPercent": 0.5, "privateBytesMeanMiB": 20},
                {"name": "lively-player-web.exe", "cpuPercent": 0.25, "privateBytesMeanMiB": 30},
                {"name": "msedgewebview2.exe", "cpuPercent": 1.0, "privateBytesMeanMiB": 100},
                {"name": "msedgewebview2.exe", "cpuPercent": 0.25, "privateBytesMeanMiB": 50, "gpu3dPercentMean": 0.5},
                {"name": "mpv.exe", "cpuPercent": 2.0, "privateBytesMeanMiB": 10}]
        split = subject.split_rows(rows)
        self.assertEqual(split["ourCode"]["cpuPercent"], 0.75)
        self.assertEqual(split["notOurs"]["cpuPercent"], 3.25)
        self.assertEqual(split["all"]["cpuPercent"], 4.0)
        self.assertEqual(split["all"]["processes"], 5)
        self.assertEqual(split["groups"]["webview2"]["processes"], 2)
        self.assertEqual(split["groups"]["webview2"]["gpu3dPercentMean"], 0.5)
        self.assertIsNone(split["ourCode"]["gpu3dPercentMean"])  # not measured is not zero

    def test_summary_keeps_split_and_drops_raw_samples(self):
        raw = {"valid": True, "processes": 1, "gpuSamples": [{}] * 50,
               "byProcess": [{"name": "Lively.exe", "cpuPercent": 1.5, "pid": 5}]}
        summary = subject.summarize(raw)
        self.assertNotIn("gpuSamples", summary)
        self.assertEqual(summary["split"]["all"]["cpuPercent"], 1.5)
        self.assertNotIn("pid", summary["processTable"][0])


class Maths(unittest.TestCase):
    def test_library_timing_requires_complete_grid_for_this_launch(self):
        with tempfile.TemporaryDirectory() as directory:
            marker = pathlib.Path(directory) / "library-ready.txt"
            self.assertIsNone(subject.library_seconds(marker, 100, 26))
            for invalid in ("99 26 0", "200 25 0", "200 26 1", "partial"):
                marker.write_text(invalid, encoding="ascii")
                self.assertIsNone(subject.library_seconds(marker, 100, 26))
            marker.write_text("250000100 26 0", encoding="ascii")
            self.assertEqual(subject.library_seconds(marker, 100, 26), 0.25)

    def test_percent_better(self):
        self.assertEqual(subject.better_percent(10, 1), 90)
        self.assertEqual(subject.better_percent(10, 0), 100)
        self.assertEqual(subject.better_percent(10, 10), 0)
        self.assertEqual(subject.better_percent(10, 15), -50)

    def test_undefined_is_none_not_a_made_up_number(self):
        for original, rewrite in ((0, 1), (None, 1), (10, None), (-1, 1), (10, -1), ("a", 1)):
            with self.subTest(original=original, rewrite=rewrite):
                self.assertIsNone(subject.better_percent(original, rewrite))

    def test_target_is_ninety_percent_inclusive(self):
        self.assertTrue(subject.meets_target(90.0))
        self.assertFalse(subject.meets_target(89.99))
        self.assertFalse(subject.meets_target(None))

    def test_table_prints_skipped_and_missing_values(self):
        text = subject.format_table({"idle": {"split": subject.split_rows([{"name": "Lively.exe", "cpuPercent": 0.1}])},
                                     "interface-open": {"skipped": "no ui"}}, {"coreStartToReadySeconds": 0.25, "x": None})
        self.assertIn("idle", text)
        self.assertIn("skipped", text)
        self.assertIn("coreStartToReadySeconds: 0.250 s", text)
        self.assertIn("x: -", text)


if __name__ == "__main__":
    unittest.main()
