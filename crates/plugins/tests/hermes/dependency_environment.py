"""Exercise dependency admission and startup using only invented wheels."""

import importlib
import json
import logging
import os
from pathlib import Path
import stat
import subprocess
import sys
from unittest.mock import patch

from dependency_world import World, plugin, start


def exercise(directory, *, reference):
    from hermes_cli.plugins_admission import DependencyConflict
    from hermes_cli.plugins_manifest import PluginManifest
    from pm.environments import install_state_dir, selected_venv, site_packages
    from pm.lock import Facts
    from pm.plugins_state import dependency_homes, read_home_selection
    from pm.publication import PluginSelection
    from pm.store import tree_digest

    world = World(directory, reference)
    root, home, profile = world.root, world.home, world.profile
    plugin(home, "alpha", "fixture-dep==1.0")
    plugin(home, "bad-core", "fixture-core==2.0")
    plugin(profile, "other", "fixture-dep==2.0")
    plugin(profile, "extra", "fixture-extra==1.0")
    original_environment = os.environ.copy()
    if reference:
        from hermes_cli.plugins_loader import PluginLoaderMixin
        from pm.environments import activate_dependencies as boot
        from pm.environments_adopt import adopt_published

        def adopt():
            return adopt_published(root)

        warn = PluginLoaderMixin()._warn_python_dependencies
        child_boot = "from pm.environments import activate_dependencies as boot"
    else:
        from ferrmes_dependency_runtime import adopt, boot

        spec = importlib.util.spec_from_file_location("_ferrmes_fixture_manifests",
                                                     Path(__file__).parents[2] / "src" / "manifests.py")
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        warn = module._warn_python_dependencies
        child_boot = "import ferrmes_library; from ferrmes_dependency_runtime import boot"

    sys.path.append(str(world.purelib))
    boot(root)
    before = importlib.util.find_spec("fixture_dep") is None
    assert profile in dependency_homes(), dependency_homes()
    core = importlib.import_module("fixture_core")
    world.enable("alpha")
    first = selected_venv(root)
    facts = install_state_dir(root) / "facts.json"
    snapshot = facts.read_bytes(), (home / "config.yaml").read_bytes(), (profile / "config.yaml").read_bytes()
    conflicts = []
    for owner, name, requirement in [(home, "bad-core", "fixture-core"), (profile, "other", "fixture-dep")]:
        try:
            world.enable(name, home=owner)
        except DependencyConflict as problem:
            assert problem.plugin == name and requirement in problem.cause, str(problem)
            conflicts.append(str(problem).split(" Resolver:")[0])
        else:
            raise AssertionError(f"admitted contradictory {name}")
        assert snapshot == (facts.read_bytes(), (home / "config.yaml").read_bytes(), (profile / "config.yaml").read_bytes())
    class DependencyMessages(logging.Handler):
        def emit(self, record):
            warnings.append(record.getMessage())

    warnings = []
    logger = logging.getLogger("hermes_cli.plugins")
    logger.setLevel(logging.INFO)
    logger.addHandler(DependencyMessages())
    manifest = PluginManifest(name="alpha", path=str(home / "plugins" / "alpha"))
    warn(manifest)
    adopted = importlib.util.find_spec("fixture_dep") is not None
    dependency = importlib.import_module("fixture_dep")
    assert dependency.VERSION == "1.0" and dependency.__file__.startswith(str(site_packages(first)))
    assert core.VERSION == "1.0"
    profile_config = profile / "config.yaml"
    publish_config = PluginSelection.publish

    def edit_then_publish(selection, program):
        with profile_config.open("a", encoding="utf-8") as config:
            config.write("unrelated: kept\n")
        return publish_config(selection, program)

    with patch.object(PluginSelection, "publish", edit_then_publish):
        world.enable("extra", home=profile)
    assert read_home_selection(profile)["unrelated"] == "kept"
    second = selected_venv(root)
    assert second != first and first.is_dir()
    assert adopt()
    assert importlib.import_module("fixture_extra").VERSION == "1.0"
    installed = home / "plugins" / "alpha"
    metadata = installed.parent / ".install-metadata.json"
    staged = plugin(directory / "staged", "alpha", "fixture-dep==2.0")
    new_metadata = {"alpha": {"source": "fixture"}}
    digest = tree_digest(installed)
    previous_facts = facts.read_bytes()
    journal = facts.with_name("publication.json")

    def interrupt_commit(*args, **kwargs):
        assert "fixture-dep==2.0" in (installed / "plugin.yaml").read_text()
        assert journal.is_file()
        raise RuntimeError("fixture stopped before publishing facts")

    with patch.object(Facts, "record_state", interrupt_commit):
        try:
            world.publish(staged, installed, new=new_metadata, digest=digest)
        except RuntimeError as problem:
            assert "fixture stopped" in str(problem)
        else:
            raise AssertionError("publication did not use the selected facts writer")
    assert facts.read_bytes() == previous_facts
    assert tree_digest(installed) == digest and not metadata.exists() and not journal.exists()
    staged = plugin(directory / "staged", "alpha", "fixture-dep==2.0")
    world.publish(staged, installed, new=new_metadata, digest=digest)
    assert json.loads(metadata.read_bytes()) == new_metadata and not staged.exists()
    assert "fixture-dep==2.0" in (installed / "plugin.yaml").read_text()
    third = selected_venv(root)
    assert third not in (first, second) and not adopt()
    assert dependency.VERSION == "1.0"
    warn(manifest)
    assert len(warnings) == 2 and "restart Hermes" in warnings[1], warnings

    check = subprocess.run([sys.executable, "-B", "-c", child_boot + """
import sqlite3, sys
from pathlib import Path
executable = sys.executable
boot(Path(sys.argv[1]))
import fixture_dep, fixture_extra
print(fixture_dep.VERSION, fixture_extra.VERSION, sys.executable == executable, sqlite3.connect(':memory:').execute('select 1').fetchone()[0])
""", str(root)], capture_output=True, text=True, env=original_environment, check=False)
    assert check.returncode == 0, check.stderr
    from pm.environments import install_key

    assert install_key(root) == first.parent.parent.parent.name
    assert first.parent.parent.name == "environments" and first.name == "venv"
    from hermes_cli.runtime_state import collect_generations

    orphan = third.parent.parent / "interrupted-fixture"
    orphan.mkdir()
    (orphan / ".lease-managed").touch()
    (orphan / ".build-incomplete").touch()
    leased = []
    removed = collect_generations(root, min_age_seconds=0, leased_generations=leased)
    assert first.parent in leased and second.parent in leased
    assert first.parent not in removed and second.parent not in removed
    assert orphan in removed and third.is_dir()
    assert stat.S_IMODE((home / "config.yaml").stat().st_mode) == 0o600
    return {
        "before_missing": before,
        "active_config": read_home_selection(home)["plugins"],
        "second_profile_config": read_home_selection(profile)["plugins"],
        "first_generation_adopted": adopted,
        "loader_messages": warnings,
        "conflicts": conflicts,
        "restarted_interpreter": check.stdout.strip(),
        "concurrent_config_preserved": True,
        "staged_tree_published": True,
        "staged_tree_rolled_back_before_commit": True,
        "live_generations_leased": True,
        "interrupted_generation_collected": True,
        "unrelated_config_preserved": "# keep this comment\nmodel: fixture\n" in (home / "config.yaml").read_text(),
    }


def main():
    reference = sys.argv[2] if len(sys.argv) > 2 else None
    start(reference)
    print(json.dumps(exercise(Path(sys.argv[1]).resolve(), reference=reference), indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
