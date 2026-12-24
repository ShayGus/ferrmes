import io, pathlib
import hermes_yaml as yaml
from utils import files
TEXT = "# top\nmodel:\n    default: \"gpt\"   # the model\n    'provider': x\n\n# apps\nplatforms:\n- name: telegram # one\n  on: yes\n-   name: slack\n    tokens: [a, 'b',   \"c\"]\n\nlong: 'a b c'\nnumber: 0x1F\nprice: 1.50\nwhen: 2024-01-02\ntext: |\n  one\n  two\nfolded: >-\n  one\n  two\nempty: {}\nnothing:\nlast: ~ # end\n"
def again(text):
    editor = yaml.roundtrip_yaml()
    out = io.StringIO()
    editor.dump(editor.load(text), out)
    return out.getvalue()
def wrong(text):
    try:
        yaml.roundtrip_yaml().load(text)
    except yaml.YAMLError as error:
        return [type(error).__name__, str(error)]

out = io.StringIO()
[hasattr(out, "write"), hasattr(out, "open"), b"abcb".translate(None, b"b"), b"ab".translate(bytes(range(1, 256)) + b"0")]

again("a: 1\n")

again("# one\na: 1 # two\n# three\nb:\n  - 1\n  # four\n  - 2\n\n\nc: x\n")

again(TEXT)

again("a: &x\n  b: 1\nc: *x\nd:\n  <<: *x\n  e: 2\n")

again("a: !!str 1\nb: !own 2\nc: !own {a: 1}\n")

again("- {}\n- false\n- 1\n- - 1\n  - 2\n- a: 1\n  b: 2\n")

again("a: \"D:\\\\Cent\\u00e9 \\n\"\nb: 'it''s'\nc: \"\\U0001F600 \u00e9\"\nd: off\ne: 'off'\nf: \"no\"\n")

again("a:\n  # only a remark\n  b: {}\n  # after\nc: []\n")

data = yaml.roundtrip_yaml().load(TEXT)
[type(data).__name__, list(data), data["model"]["default"], type(data["model"]["default"]).__name__, data["number"], data["price"], str(data["when"]), data["platforms"][1]["tokens"], data["text"], data["folded"], data["last"]]

path = pathlib.Path(T) / "config.yaml"
path.write_text(TEXT)
files.atomic_roundtrip_yaml_update(path, "model.default", "other")
path.read_text()

path = pathlib.Path(T) / "config.yaml"
path.write_text(TEXT)
files.atomic_roundtrip_yaml_update(path, "approvals.mode", "off")
files.atomic_roundtrip_yaml_update(path, "platforms", None)
path.read_text()

path = pathlib.Path(T) / "config.yaml"
path.write_text(TEXT)
files.atomic_roundtrip_yaml_patch(path, set_keys={"model.default": None, "new.list": [1, "yes", {"a": [], "b": {}}], "new.text": "a\nb\n"}, unset_keys=("model.provider",))
path.read_text()

path = pathlib.Path(T) / "config.yaml"
files.atomic_roundtrip_yaml_update(path, "a.b.c", "x: y # no")
path.read_text()

path = pathlib.Path(T) / "config.yaml"
path.write_text(TEXT)
files.atomic_roundtrip_yaml_save(path, {"model": {"default": "m2", "provider": "x"}, "platforms": [{"name": "telegram", "on": True}], "number": 31})
path.read_text()

path = pathlib.Path(T) / "config.yaml"
[files.atomic_roundtrip_yaml_create_exclusive(path, {"a": 1, "b": ["on", "x"]}), files.atomic_roundtrip_yaml_create_exclusive(path, {"a": 2}), path.read_text()]

[yaml.safe_dump({"b": [1, {"x": "off"}], "a": "\U0001F600", "c": {}, "d": "a: b", "e": 1.0, "f": None, "g": "1"}), yaml.safe_dump({"b": 1, "a": 2}, sort_keys=False), yaml.safe_dump([1, [2, 3]], default_flow_style=True), yaml.safe_dump({"a": "x " * 60})]

[yaml.text_load("a: 1.10\nb: [yes, 'x']\n"), yaml.safe_load("a: 1.10\nb: [yes, 'x']\nc: {d: http://h}\n")]

[wrong("a: b: c\n"), wrong("a: [1\n"), wrong("a: 1\na: 2\n"), wrong("\tx: 1\n"), wrong("a: *no\n")]
