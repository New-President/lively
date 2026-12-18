"""False-positive checks for whole-app performance claims; runs no workloads."""
import copy
import datetime as dt
import json
import pathlib
import subprocess
import sys
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import patch

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import whole_app as subject


def report(role, index, factor=1):
    begin = dt.datetime(2026, 12, 16, tzinfo=dt.timezone.utc) + dt.timedelta(seconds=index * 130)
    rows = [{"pid": 1, "name": "Lively.exe", "cpuPercent": 2 * factor,
             "privateMiB": 20 * factor, "gpu3dPercentMean": .2 * factor},
            {"pid": 2, "name": "Lively.Player.Web.exe", "cpuPercent": 8 * factor,
             "privateMiB": 180 * factor, "gpu3dPercentMean": .8 * factor}]
    return {"schemaVersion": 1, "scope": subject.SCOPE, "role": role, "smoke": False,
            "root": {"pid": 1, "path": "C:\\fixture\\Lively.exe", "sha256": ("a" if role == "upstream" else "b") * 64},
            "binaries": {"c:\\fixture\\lively.exe": ("a" if role == "upstream" else "b") * 64,
                         "c:\\fixture\\lively.player.web.exe": "d" * 64},
            "machine": {"name": "fixture", "logicalProcessors": 12},
            "workload": {"arrangement": "per", "cadence": "native", "mirror": False,
                         "playback": "running", "telemetry": {"hardware": True, "audio": False},
                         "displays": [{"bounds": [0, 0, 1920, 1080], "wallpaperSha256": "c" * 64,
                                       "settings": {"properties": {}, "volume": 75}}]},
            "measurement": {"schemaVersion": 2, "valid": True, "invalidReasons": [],
                            "rootProcessId": 1, "treeChanged": False, "processes": 2, "logicalProcessors": 12,
                            "concurrentBuildRunning": False, "concurrentLivelyRunning": False,
                            "counterErrors": [], "seconds": 120, "systemCpuPercent": 12,
                            "gpuAvailable": True,
                            "gpuSampleTimes": [{"elapsedSeconds": n * 12} for n in range(10)],
                            "startedAt": begin.isoformat(), "endedAt": (begin + dt.timedelta(seconds=120)).isoformat(),
                            "cpuPercent": 10 * factor, "privateMiB": 200 * factor,
                            "gpu3dPercentMean": factor, "byProcess": rows}}


def pairs(factor=.05):
    return [report(role, i, 1 if role == "upstream" else factor)
            for i, role in enumerate(["upstream", "rewrite", "rewrite", "upstream", "upstream", "rewrite"])]


class Comparison(unittest.TestCase):
    def test_matched_repeated_resource_savings_do_not_certify_the_rewrite(self):
        result = subject.compare(pairs())
        self.assertTrue(result["resourceBudgetMetInEveryPair"])
        self.assertEqual(result["reductions"]["cpuPercent"]["medianReductionPercent"], 95)
        self.assertFalse(result["fullRewriteGoalProven"])

    def test_strictly_more_than_ninety_and_every_metric_in_every_pair(self):
        self.assertFalse(subject.compare(pairs(.1))["resourceBudgetMetInEveryPair"])
        values = pairs()
        values[-1]["measurement"]["privateMiB"] = 30
        values[-1]["measurement"]["byProcess"][0]["privateMiB"] = 10
        values[-1]["measurement"]["byProcess"][1]["privateMiB"] = 20
        result = subject.compare(values)
        self.assertFalse(result["resourceBudgetMetInEveryPair"])
        self.assertEqual(result["reductions"]["privateMiB"]["minimumReductionPercent"], 85)

    def test_rejects_unmatched_workloads_including_telemetry_and_visible_cadence(self):
        for path, value in [("cadence", "15fps"), ("mirror", True), ("playback", "hidden"),
                            ("telemetry", {"hardware": False}), ("arrangement", "span")]:
            with self.subTest(path=path):
                values = pairs()
                values[1]["workload"][path] = value
                with self.assertRaises(subject.Invalid):
                    subject.compare(values)

    def test_rejects_legacy_smoke_short_noisy_or_incomplete_measurements(self):
        changes = [("schemaVersion", 1), ("valid", False), ("treeChanged", True),
                   ("concurrentBuildRunning", True), ("concurrentLivelyRunning", True),
                   ("counterErrors", ["query failed"]), ("seconds", 10), ("systemCpuPercent", 99),
                   ("gpuAvailable", False), ("gpuSampleTimes", [{"elapsedSeconds": 0}]),
                   ("cpuPercent", float("nan")), ("privateMiB", None)]
        for key, value in changes:
            with self.subTest(key=key):
                values = pairs()
                values[1]["measurement"][key] = value
                with self.assertRaises(subject.Invalid):
                    subject.compare(values)
        for key, value in [("scope", "player-only"), ("smoke", True)]:
            values = pairs()
            values[1][key] = value
            with self.assertRaises(subject.Invalid):
                subject.compare(values)

    def test_rejects_overlap_binary_drift_and_unbalanced_order(self):
        values = pairs()
        values[1]["measurement"]["startedAt"] = values[0]["measurement"]["startedAt"]
        with self.assertRaises(subject.Invalid):
            subject.compare(values)
        values = pairs()
        values[1]["root"]["sha256"] = "e" * 64
        with self.assertRaises(subject.Invalid):
            subject.compare(values)
        values = [report(role, i) for i, role in enumerate(["upstream", "rewrite"] * 3)]
        with self.assertRaises(subject.Invalid):
            subject.compare(values)
        with self.assertRaises(subject.Invalid):
            subject.compare(pairs()[:2])

    def test_rejects_misattributed_process_totals_and_zero_baselines(self):
        values = pairs()
        values[1]["measurement"]["byProcess"][0]["name"] = "conhost.exe"
        with self.assertRaises(subject.Invalid):
            subject.compare(values)
        values = pairs()
        values[1]["measurement"]["cpuPercent"] = 0
        with self.assertRaises(subject.Invalid):
            subject.compare(values)
        values = pairs()
        for item in values:
            if item["role"] == "upstream":
                item["measurement"]["gpu3dPercentMean"] = 0
                for process in item["measurement"]["byProcess"]:
                    process["gpu3dPercentMean"] = 0
        with self.assertRaises(subject.Invalid):
            subject.compare(values)

    def test_input_is_not_mutated(self):
        values = pairs()
        before = copy.deepcopy(values)
        subject.compare(values)
        self.assertEqual(before, values)

    def test_rejects_changed_player_even_when_core_is_unchanged(self):
        values = pairs()
        values[1]["binaries"]["c:\\fixture\\lively.player.web.exe"] = "e" * 64
        with self.assertRaises(subject.Invalid):
            subject.compare(values)

    def test_tree_excludes_false_children_of_reused_parent_pid(self):
        processes = [
            {"ProcessId": 1, "ParentProcessId": 0, "createdAt": "2026-12-16T01:00:00Z"},
            {"ProcessId": 2, "ParentProcessId": 1, "createdAt": "2026-12-16T00:00:00Z"},
            {"ProcessId": 3, "ParentProcessId": 1, "createdAt": "2026-12-16T01:00:01Z"},
            {"ProcessId": 4, "ParentProcessId": 3, "createdAt": "2026-12-16T01:00:02Z"}]
        self.assertEqual({p["ProcessId"] for p in subject.tree_processes(processes, 1)}, {1, 3, 4})


class Collection(unittest.TestCase):
    def test_subprocess_deadline_terminates_helper_and_releases_owned_quiet_lock(self):
        # Exercise subprocess.run's real timeout/kill path using a disposable
        # sleeping Python helper in place of PowerShell; no workload is started.
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            (root / "bench").mkdir()
            actual_run = subprocess.run
            actual_popen = subprocess.Popen
            helpers = []

            def tracked_helper(*args, **kwargs):
                helper = actual_popen(*args, **kwargs)
                helpers.append(helper)
                return helper

            def stalled_helper(*_, **kwargs):
                return actual_run([subject.sys.executable, "-c", "import time; time.sleep(60)"], **kwargs)

            with patch.object(subject, "ROOT", root), patch.object(subject.subprocess, "run", side_effect=stalled_helper), \
                    patch.object(subject.subprocess, "Popen", side_effect=tracked_helper):
                with self.assertRaises(subprocess.TimeoutExpired):
                    with subject.quiet_window():
                        subject.powershell("never reached", timeout=.1)
            self.assertFalse((root / "bench/QUIET").exists())
            self.assertEqual(len(helpers), 1)
            self.assertIsNotNone(helpers[0].poll(), "timed-out helper survived quiet-lock release")

    def test_quiet_lock_cleans_up_after_failure_but_preserves_an_existing_owner(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            (root / "bench").mkdir()
            lock = root / "bench/QUIET"
            with patch.object(subject, "ROOT", root):
                with self.assertRaisesRegex(RuntimeError, "collection failed"):
                    with subject.quiet_window():
                        self.assertTrue(lock.exists())
                        raise RuntimeError("collection failed")
                self.assertFalse(lock.exists())
                lock.write_text("other owner", encoding="utf-8")
                with self.assertRaises(FileExistsError):
                    with subject.quiet_window():
                        self.fail("must not take over someone else's lock")
                self.assertEqual(lock.read_text(encoding="utf-8"), "other owner")

    def test_collection_keeps_raw_evidence_and_rejects_child_binary_changes(self):
        fixture = report("rewrite", 0)
        raw = fixture["measurement"]
        created = raw["startedAt"]
        processes = [{"ProcessId": row["pid"], "ParentProcessId": 0 if row["pid"] == 1 else 1,
                      "Name": row["name"], "ExecutablePath": "C:\\fixture\\" + row["name"],
                      "createdAt": created} for row in raw["byProcess"]]
        for row in raw["byProcess"]:
            row["createdAt"] = created
        snapshot = {"screens": [{"bounds": [0, 0, 1920, 1080], "device": "fixture", "primary": True}],
                    "processes": processes}
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            workload = root / "workload.json"
            workload.write_text(json.dumps(fixture["workload"]), encoding="utf-8")

            def measure(command, **_):
                pathlib.Path(command[command.index("-Out") + 1]).write_text(json.dumps(raw), encoding="utf-8")

            def digest(path):
                return ("b" if pathlib.PureWindowsPath(path).name.lower() == "lively.exe" else "d") * 64

            args = SimpleNamespace(pid=1, seconds=120, role="rewrite", workload=workload, out=root / "accepted.json")
            with patch.object(subject.sys, "platform", "win32"), patch.object(subject, "inventory", return_value=snapshot), \
                    patch.object(subject.platform, "node", return_value="fixture"), \
                    patch.object(subject.platform, "version", return_value="fixture"), \
                    patch.object(subject, "fingerprint", side_effect=digest), patch.object(subject.subprocess, "run", side_effect=measure) as execute:
                subject.collect(args)
                self.assertEqual(execute.call_count, 1)
                self.assertIn(str(subject.ROOT / "bench/measure.ps1"), execute.call_args.args[0])
            self.assertTrue(args.out.exists())
            self.assertFalse(json.loads(args.out.read_text())["measurement"]["treeChanged"])

            args.out = root / "rejected.json"
            calls = 0

            def changed_digest(path):
                nonlocal calls
                calls += 1
                if calls > 4 and pathlib.PureWindowsPath(path).name.lower() != "lively.exe":
                    return "e" * 64
                return digest(path)

            with patch.object(subject.sys, "platform", "win32"), patch.object(subject, "inventory", return_value=snapshot), \
                    patch.object(subject, "fingerprint", side_effect=changed_digest), patch.object(subject.subprocess, "run", side_effect=measure):
                with self.assertRaisesRegex(subject.Invalid, "binary changed"):
                    subject.collect(args)
            self.assertFalse(args.out.exists())
            self.assertTrue(args.out.with_suffix(".json.measurement.json").exists())


if __name__ == "__main__":
    unittest.main()
