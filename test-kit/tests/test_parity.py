import contextlib
import gzip
import importlib.util
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch


KIT = Path(__file__).resolve().parents[1]


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


parity = load("hkit_parity_tests", KIT / "parity.py")


def run(result="passed", **fields):
    return dict(result=result, why="synthetic outcome", gateways_started=0, gateways_shared=0, **fields)


class NotPorted(RuntimeError):
    def __init__(self, name, pytrace=False):
        super().__init__(name)


class Marks(unittest.TestCase):
    def mark(self, hermes, rust, hand=None):
        return list(parity.marks(hermes, rust, hand or {}))[0][1]

    def test_missing_case_prevents_every_mark(self):
        hermes = {"test_vector[a]": run(), "test_vector[b]": run()}
        for row in (run(rust_missing=["gateway:missing"]), run("failed", rust_calls=1), run(rust_calls=1)):
            with self.subTest(row=row):
                self.assertIsNone(self.mark(hermes, {"test_vector[a]": row},
                                            {"test_vector": ("needs oracle", "synthetic reason")}))

    def test_parameter_names_can_change_only_within_the_same_test(self):
        hermes = {"test_vector[a]": run(), "test_vector[pid=1]": run()}
        rust = {"test_vector[a]": run(rust_calls=1), "test_vector[pid=2]": run(rust_calls=1)}
        self.assertEqual(self.mark(hermes, rust), "passes")
        rust["other_test[pid=2]"] = rust.pop("test_vector[pid=2]")
        self.assertIsNone(self.mark(hermes, rust))

    def retry_mark(self, first, second):
        hermes = {"test_vector[fixed]": run(), "test_vector[pid=1]": run()}
        rows = [{"tests": ["test_vector"]},
                *({"id": name, **row} for name, row in first.items()),
                {"tests": ["test_vector"]},
                *({"id": name, **row} for name, row in second.items())]
        rust, failures = parity.read_results(io.StringIO("".join(json.dumps(row) + "\n" for row in rows)), hermes)
        self.assertEqual(set(rust), set(second))
        return list(parity.marks(hermes, rust, {"test_vector": ("needs oracle", "synthetic reason")}, failures))[0][1]

    def test_pid_retry_can_complete_an_incomplete_first_attempt(self):
        self.assertEqual(self.retry_mark({"test_vector[pid=2]": run(rust_calls=1)},
                                         {"test_vector[pid=3]": run(rust_calls=1),
                                          "test_vector[fixed]": run(rust_calls=1)}), "passes")

    def test_incomplete_pid_attempts_cannot_supply_each_others_cases(self):
        self.assertIsNone(self.retry_mark({"test_vector[pid=2]": run(rust_calls=1)},
                                          {"test_vector[pid=3]": run(rust_calls=1)}))

    def test_successful_pid_retry_cannot_hide_an_earlier_rust_failure(self):
        first = {"test_vector[pid=2]": run("failed", rust_calls=1)}
        self.assertEqual(self.retry_mark(first, {"test_vector[pid=3]": run(rust_calls=1),
                                                "test_vector[fixed]": run(rust_calls=1)}), "fails")
        self.assertIsNone(self.retry_mark(first, {"test_vector[pid=3]": run(rust_calls=1)}))

    def test_retry_without_results_clears_earlier_cases(self):
        self.assertIsNone(self.retry_mark({"test_vector[pid=2]": run(rust_calls=1)}, {}))

    def test_replacing_one_test_preserves_other_tests(self):
        rows = [{"id": "other_test", **run(rust_calls=1)}, {"tests": ["test_vector"]},
                {"id": "test_vector[pid=2]", **run(rust_calls=1)}, {"tests": ["test_vector"]},
                {"id": "test_vector[pid=3]", **run(rust_calls=1)}]
        rust, failures = parity.read_results(io.StringIO("".join(json.dumps(row) + "\n" for row in rows)), {})
        self.assertEqual(set(rust), {"other_test", "test_vector[pid=3]"})
        self.assertEqual(failures, {})

    def test_failures_of_cases_not_passing_on_hermes_are_not_retained(self):
        hermes = {"test_vector[fixed]": run(), "test_vector[not_judged]": run("failed")}
        rows = [{"id": "test_vector[not_judged]", **run("failed", rust_calls=1)},
                {"tests": ["test_vector"]}, {"id": "test_vector[fixed]", **run(rust_calls=1)}]
        rust, failures = parity.read_results(io.StringIO("".join(json.dumps(row) + "\n" for row in rows)), hermes)
        self.assertEqual(list(parity.marks(hermes, rust, {}, failures))[0][1], "passes")

    def test_handwritten_marks_require_no_scoped_calls_in_any_case(self):
        hermes = {"test_vector[a]": run(), "test_vector[b]": run("skipped")}
        hand = {"test_vector": ("needs oracle", "synthetic reason")}
        for fields in ({"rust_calls": 1}, {"rust_missing": ["gateway:missing"]},
                       {"gateways_started": 1}, {"gateways_shared": 1},
                       {"rust_other_part": True, "gateways_started": 1}):
            rust = {"test_vector[a]": run(), "test_vector[b]": {**run(), **fields}}
            with self.subTest(fields=fields):
                self.assertNotEqual(self.mark(hermes, rust, hand), "needs oracle")
        for row in (run(), run(rust_calls=1, rust_missing=["agent:missing"], rust_other_part=True)):
            self.assertEqual(self.mark(hermes, {"test_vector[a]": row}, hand), "needs oracle")

    def test_scoped_missing_call_cannot_be_overridden(self):
        self.assertEqual(self.mark({"test": run()}, {"test": run(rust_calls=1, rust_missing=["gateway:missing"])},
                                   {"test": ("needs oracle", "synthetic reason")}), "not ported")

    def test_cli_selects_only_unmarked_tests_and_reports_changes(self):
        hermes = {"tests/a.py::test[a]": {**run(), "packages": "plain"},
                  "tests/a.py::test[b]": {**run(), "packages": "plain"},
                  "tests/a.py::failed": {**run(), "packages": "plain"}}
        with tempfile.TemporaryDirectory(dir=KIT) as folder:
            root = Path(folder)
            (root / "results").mkdir()
            (root / "lists").mkdir()
            (root / "lists/marked_by_hand.tsv").write_text("")
            baseline = root / "results/parity.tsv.gz"
            with gzip.open(root / "results/hermes.json.gz", "wt") as file:
                json.dump(hermes, file)
            with gzip.open(baseline, "wt") as file:
                file.write("tests/a.py::test\tfails\treason\ntests/a.py::failed\tfails\treason\n")
            saved = baseline.read_bytes()
            results = root / "runs.jsonl"
            rows = [{"id": "tests/a.py::test[a]", **run(rust_missing=["gateway:missing"])},
                    {"id": "tests/a.py::failed", **run("failed", rust_calls=1)}]
            results.write_text("".join(json.dumps(row) + "\n" for row in rows))

            def cli(*args):
                output = io.StringIO()
                with patch.object(parity, "KIT", root), patch.object(parity, "MARKS", baseline), \
                        patch.object(sys, "argv", ["parity.py", *map(str, args)]), contextlib.redirect_stdout(output):
                    try:
                        parity.main()
                    except SystemExit as error:
                        return error.code, output.getvalue()
                return 0, output.getvalue()

            self.assertEqual(cli("--tests", "plain", results), (0, "tests/a.py::test\n"))
            code, output = cli(results)
            self.assertEqual(code, 1)
            self.assertIn("mark changed: tests/a.py::test fails -> no mark", output)
            rows.append({"id": "tests/a.py::test[b]", **run(rust_missing=["gateway:missing"])})
            results.write_text("".join(json.dumps(row) + "\n" for row in rows))
            self.assertEqual(cli("--tests", "plain", results), (0, ""))
            code, output = cli(results)
            self.assertEqual(code, 0)
            self.assertIn("mark changed: tests/a.py::test fails -> not ported", output)
            rows.append({"id": "tests/a.py::test[a]", **run("failed", rust_calls=1)})
            results.write_text("".join(json.dumps(row) + "\n" for row in rows))
            self.assertNotIn("mark changed: tests/a.py::test", cli(results)[1])
            self.assertEqual(baseline.read_bytes(), saved)
            with gzip.open(baseline, "wt") as file:
                file.write("tests/a.py::test\tpasses\treason\ntests/a.py::failed\tfails\treason\n")
            self.assertEqual(cli(results)[0], 1)

    def test_shell_retries_only_unmarked_tests_with_one_file_per_process(self):
        with tempfile.TemporaryDirectory(dir=KIT) as folder:
            root = Path(folder)
            for name in ("results", "lists", "bin", "hermes", "tmp"):
                (root / name).mkdir()
            for name in ("parity.py", "parity.sh"):
                shutil.copy2(KIT / name, root / name)
            (root / "lists/marked_by_hand.tsv").write_text("")
            tests = ["tests/a.py::partial[fixed]", "tests/a.py::partial[pid=1]",
                     "tests/a.py::failed_partial[fixed]", "tests/a.py::failed_partial[pid=1]",
                     "tests/a.py::failed", "tests/b.py::missing"]
            with gzip.open(root / "results/hermes.json.gz", "wt") as file:
                json.dump({name: {**run(), "packages": "plain"} for name in tests}, file)
            with gzip.open(root / "results/parity.tsv.gz", "wt") as file:
                file.write("tests/a.py::partial\tnot ported\treason\n"
                           "tests/a.py::failed_partial\tfails\treason\n"
                           "tests/a.py::failed\tfails\treason\ntests/b.py::missing\tnot ported\treason\n")
            runner = root / "runner"
            runner.write_text(f"#!{sys.executable}\n" + """
import json, os, pathlib, sys
root = pathlib.Path(__file__).resolve().parents[2]
batch = sys.argv[sys.argv.index('--batch-size') + 1]
tests = pathlib.Path(os.environ['HKIT_TESTS']).read_text().splitlines()
with (root / 'calls.jsonl').open('a') as file:
    file.write(json.dumps([batch, tests]) + '\\n')
with (pathlib.Path(__file__).resolve().parents[1] / 'results.jsonl').open('a') as file:
    for test in tests:
        cases = ['[pid=100]'] if batch == '10' and test.endswith('partial') else ['[fixed]', '[pid=200]'] if test.endswith('partial') else ['']
        if batch == '10' and test.endswith('missing'):
            continue
        for case in cases:
            row = dict(id=test + case, result='failed', why='synthetic', gateways_started=0, gateways_shared=0, rust_calls=1)
            if test.endswith('failed_partial'):
                row['result'] = 'failed' if batch == '10' else 'passed'
            elif not test.endswith('failed'):
                row['rust_missing'] = ['gateway:missing']
            file.write(json.dumps(row) + '\\n')
""")
            runner.chmod(0o755)
            setup = root / "make_env.sh"
            setup.write_text('#!/bin/sh\nmkdir -p "$2/bin"\ncp "$(dirname "$0")/runner" "$2/bin/python"\n')
            setup.chmod(0o755)
            cargo = root / "bin/cargo"
            cargo.write_text('#!/bin/sh\n[ "$1" != test ] || echo \'{"executable":"unused","profile":{"test":true}}\'\n')
            cargo.chmod(0o755)
            completed = subprocess.run(["sh", str(root / "parity.sh"), "plain", "chat", str(root / "hermes")],
                                       env={**os.environ, "PATH": f"{root / 'bin'}:{os.environ['PATH']}",
                                            "TMPDIR": str(root / "tmp")}, capture_output=True, text=True)
            self.assertEqual(completed.returncode, 0, completed.stdout + completed.stderr)
            calls = [json.loads(line) for line in (root / "calls.jsonl").read_text().splitlines()]
            self.assertEqual(calls, [["10", ["tests/a.py::failed", "tests/a.py::failed_partial", "tests/a.py::partial", "tests/b.py::missing"]],
                                     ["1", ["tests/a.py::failed_partial", "tests/a.py::partial", "tests/b.py::missing"]]])
            self.assertNotIn("mark changed:", completed.stdout)


class SourceIdentity(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory(dir=KIT)
        self.addCleanup(self.folder.cleanup)
        self.root = Path(self.folder.name) / "checkout"
        (self.root / "gateway").mkdir(parents=True)
        (self.root / "tests").mkdir()
        self.alias = Path(self.folder.name) / "alias"
        self.alias.symlink_to(self.root, target_is_directory=True)
        self.calls = []
        self.bridge = SimpleNamespace(log="synthetic log", ported=lambda: [],
                                      ask=lambda name, args: self.calls.append(name))
        modules = patch.dict(sys.modules, hkit_bridge=SimpleNamespace(
            CONF={"checkout": str(self.alias)}, BRIDGE=self.bridge, NotPorted=NotPorted))
        modules.start()
        self.addCleanup(modules.stop)
        self.source = load("hkit_source", KIT / "switch/hkit_source.py")
        self.layer = load("hkit_layer", KIT / "switch/hkit_layer.py")
        self.definitions = load("hkit_definitions", KIT / "switch/hkit_definitions.py")

    def test_symlinked_functions_are_intercepted(self):
        source = self.root / "gateway/sample.py"
        source.write_text("def probe():\n    return 'python answer'\n")
        modules = [load("probe_canonical", source), load("probe_alias", self.alias / "gateway/sample.py")]
        with patch.object(self.layer, "stop_soon"):
            self.layer.install()
            try:
                for module in modules:
                    with self.assertRaisesRegex(RuntimeError, "gateway.sample:probe"):
                        module.probe()
            finally:
                self.layer.remove()
        self.assertEqual(self.calls, ["gateway.sample:probe"] * 2)
        self.assertEqual(self.source.source_path("<hkit>"), "<hkit>")
        self.assertEqual(self.source.source_path(""), "")

    def test_symlinked_imports_receive_ported_bodies(self):
        source = self.root / "gateway/sample.py"
        source.write_text("def probe():\n    return 'python answer'\n")
        self.bridge.ported = lambda: ["gateway.sample:probe"]
        with patch.object(self.layer, "call_rust", return_value="rust answer"):
            self.layer.install()
            try:
                module = load("probe_ported", self.alias / "gateway/sample.py")
                self.assertEqual(module.probe(), "rust answer")
                self.layer.turn_off()
                self.assertEqual(module.probe(), "python answer")
            finally:
                self.layer.remove()

    def test_classmethod_keeps_the_bound_class_and_recovers_its_original_body(self):
        source = self.root / "gateway/sample.py"
        source.write_text(
            "class Card:\n"
            "    @classmethod\n"
            "    def parse(cls, raw):\n"
            "        return cls.__name__, raw\n"
            "class Child(Card):\n"
            "    pass\n")
        name = "gateway.sample:Card.parse"
        self.bridge.ported = lambda: [name]
        with patch.object(self.layer, "call_rust", return_value="rust answer") as call:
            self.layer.install()
            try:
                module = load("class_ported", source)
                self.assertEqual(module.Child.parse("data"), "rust answer")
                call.assert_called_once_with(name, {"cls": module.Child, "raw": "data"})
                self.layer.turn_off()
                self.assertEqual(module.Child.parse("data"), ("Child", "data"))
            finally:
                self.layer.remove()

    def test_definition_discovery_follows_symlinked_tests_and_modules(self):
        (self.root / "gateway/sample.py").write_text("VALUE = 42\nclass Record:\n    pass\n")
        (self.root / "tests/test_sample.py").write_text(
            "from sample_defs import VALUE, Record\ndef check():\n    assert VALUE == 42\n    assert Record\n")
        sample = load("sample_defs", self.alias / "gateway/sample.py")
        test = load("test_sample", self.alias / "tests/test_sample.py")
        item = SimpleNamespace(function=test.check, _fixtureinfo=SimpleNamespace(argnames=[], name2fixturedefs={}))
        self.assertEqual(self.definitions.read_by(item), {"sample_defs:VALUE": 42, "sample_defs:Record": sample.Record})


if __name__ == "__main__":
    unittest.main()
