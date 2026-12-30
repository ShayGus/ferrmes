"""The syntax checks of a file after an edit: `tools/builtin/files/lint.py` of Hermes Agent v1.0.8 (MIT, see
test-kit/HERMES-LICENSE). Each one returns None for a good text, "__SKIP__" without its library, or the error."""

import tomllib


def check_yaml(data):
    try:
        from ruamel.yaml import YAML
        from ruamel.yaml.error import YAMLError
    except ImportError:
        return "__SKIP__"
    try:
        for _event in YAML(typ="safe").parse(data.decode("utf-8", "surrogateescape")):
            pass
        return None
    except YAMLError as e:
        return f"YAMLError: {e}"
    except Exception as e:
        return f"{type(e).__name__}: {e}"


def check_toml(data):
    try:
        tomllib.loads(data.decode("utf-8", "surrogateescape"))
        return None
    except Exception as e:
        return f"{type(e).__name__}: {e}"


def check_python(data):
    try:
        compile(data, "<edit>", "exec", dont_inherit=True)
        return None
    except SyntaxError as e:
        loc = f" (line {e.lineno}, column {e.offset})" if e.lineno else ""
        return f"{type(e).__name__}: {e.msg}{loc}"
    except Exception as e:
        return f"{type(e).__name__}: {e}"


CHECKS = {".py": check_python, ".toml": check_toml, ".yaml": check_yaml, ".yml": check_yaml}


def check(extension, data):
    """Bytes, because half of a surrogate pair in an error cannot leave Python as text."""
    error = CHECKS[extension](data)
    return None if error is None else error.encode("utf-8", "surrogateescape")
