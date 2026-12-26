"""Asks the YAML reader of Hermes v1.0.8 what is right for the Rust package `ferrmes-yaml` and the channels.

    yaml_oracle.py HERMES texts CASES    prints what the reader makes of each text: `repr`, or the class of the error
    yaml_oracle.py HERMES conversions CASES    prints what `str`, `float`, `int` and the `str` of a key make of the value of
                                         each text. An error is null
    yaml_oracle.py HERMES ports CASES    prints the address of the webhook server with each text as its port, and what the
                                         check of config.yaml says
"""

import json
import os
import sys
import tempfile
import warnings
from pathlib import Path

HERMES, PART, CASES = sys.argv[1:]
sys.path.insert(0, HERMES)


def in_texts(cases):
    import hermes_yaml

    def answer(text):
        try:
            return {"value": repr(hermes_yaml.safe_load(text))}
        except Exception as error:
            return {"error": type(error).__name__}

    return quiet(answer, cases)


def in_conversions(cases):
    import hermes_yaml

    def converted(kind, value):
        try:
            return str(kind(value))
        except (TypeError, ValueError, OverflowError):
            return None

    def answer(text):
        value = hermes_yaml.safe_load(text)
        try:
            key = str(*hermes_yaml.safe_load(f"{{? {text} : 1}}"))
        except hermes_yaml.YAMLError:
            key = None  # a map is no key
        return {"text": text, "str": str(value), "float": converted(float, value), "int": converted(int, value), "key": key}

    return quiet(answer, cases)


def in_ports(cases):
    # The first import looks for a home.
    with tempfile.TemporaryDirectory() as home:
        os.environ |= {"HOME": home, "HERMES_HOME": home}
        from gateway.readiness import _probe_config
        from hermes_cli.webhook import _get_webhook_base_url

    def answer(port):
        with tempfile.TemporaryDirectory() as home:
            os.environ["HERMES_HOME"] = home
            text = f"platforms: {{webhook: {{enabled: true, extra: {{port: {port}}}}}}}\n"
            Path(home, "config.yaml").write_text(text, encoding="utf-8")
            return {"port": port, "url": _get_webhook_base_url(), "check": _probe_config(Path(home))}

    return quiet(answer, cases)


# The reader warns about numbers such as 1e3. An import of Hermes sets the filter back.
def quiet(answer, cases):
    warnings.simplefilter("ignore")
    return [answer(case) for case in cases]


cases = json.loads(Path(CASES).read_text(encoding="utf-8"))
json.dump({"texts": in_texts, "conversions": in_conversions, "ports": in_ports}[PART](cases), sys.stdout, ensure_ascii=False, indent=0)
print()
