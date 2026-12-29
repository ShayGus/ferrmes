#!/usr/bin/env python3
"""Record dependency declarations and non-interactive consent from Hermes v1.0.8."""

import io
import json
import os
from pathlib import Path
import sys
import tempfile
from unittest.mock import patch


def answers():
    from hermes_cli.plugins_cmd_install import _install_plugin_python_deps
    from pm.plugin_declarations import read_python_declaration
    from rich.console import Console

    cases = {
        "empty": {},
        "requirements-file": {"requirements.txt": "invented-package==1.0\n"},
        "legacy": {"plugin.yaml": "python_dependencies: [invented-package==1.0]\npip_dependencies: [invented-package==1.0, other-invented]\n"},
        "modern": {"plugin.yaml": "python_dependencies: [ignored-invented]\n",
                   "pyproject.toml": '[project]\nname = "sample"\ndependencies = ["invented-package>=1"]\n'},
        "tooling": {"plugin.yml": "pip_dependencies: [invented-package]\n",
                    "pyproject.toml": '[tool.ruff]\nline-length = 100\n'},
        "external": {"plugin.yaml": "python_runtime: external\npython_dependencies: ['not valid @@@']\n"},
        "invalid": {"plugin.yaml": "python_dependencies: not-a-list\n"},
        "invalid-modern": {"pyproject.toml": '[project]\ndependencies = [false]\n'},
        "marker": {"plugin.yaml": 'python_dependencies: ["invented-package; python_version < \'3.0\'"]\n'},
        "node": {"package.json": "{}\n"},
        "both": {"package.json": "{}\n", "plugin.yaml": "python_dependencies: [invented-package]\n"},
    }
    results = {}
    for name, files in cases.items():
        with tempfile.TemporaryDirectory() as directory:
            tree = Path(directory)
            for path, text in files.items():
                (tree / path).write_text(text, encoding="utf-8")

            def scrub(value):
                return value.replace(str(tree), "PLUGIN") if isinstance(value, str) else value

            result = {}
            try:
                declaration = read_python_declaration(tree)
                result["declaration"] = {
                    "files": [path.name for path in declaration.files],
                    "requirements": list(declaration.requirements),
                    "install_requirements": list(declaration.install_requirements),
                    "external": declaration.external,
                }
            except Exception as exc:
                result["declaration"] = {"error": scrub(str(exc)), "type": type(exc).__name__}
            for assume in (False, True):
                output = io.StringIO()
                console = Console(file=output, force_terminal=False, width=160)
                allowed, reason = _install_plugin_python_deps({"name": "sample"}, tree, console, assume_yes=assume)
                result["yes" if assume else "headless"] = [allowed, scrub(reason), output.getvalue()]
            if name in ("node", "both"):
                from pm import workspace

                for answer, failure in (("n", None), ("y", None), ("y", "npm ci exited 2: fixture")):
                    output = io.StringIO()
                    console = Console(file=output, force_terminal=False, width=160)
                    prompts = []

                    def input_answer(prompt):
                        prompts.append(prompt)
                        return answer

                    with (patch.object(sys.stdin, "isatty", return_value=True),
                          patch.object(sys.stdout, "isatty", return_value=True),
                          patch("builtins.input", input_answer),
                          patch.object(workspace, "install_node_sidecar", return_value=failure) as install_node):
                        allowed, reason = _install_plugin_python_deps({"name": "sample"}, tree, console, assume_yes=True)
                    if answer == "y":
                        install_node.assert_called_once_with(tree, explicit=True)
                    else:
                        install_node.assert_not_called()
                    result[f"tty-{answer}{'-failed' if failure else ''}"] = [allowed, reason, prompts, output.getvalue()]
            results[name] = result
    return results


if __name__ == "__main__":
    if sys.argv[1] == "--ferrmes":
        import ferrmes_library  # noqa: F401
    else:
        sys.path.insert(0, sys.argv[1])
    with tempfile.TemporaryDirectory() as home:
        os.environ["HERMES_HOME"] = home
        print(json.dumps(answers(), indent=2, sort_keys=True, ensure_ascii=False))
