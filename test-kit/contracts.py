"""Writes crates/contracts/src/contracts.json: the shape of each message of the gateway, from the pydantic models of Hermes.

usage: test-kit/venv/bin/python test-kit/contracts.py [--write]     without --write it says if the file is old
"""
import enum
import importlib
import json
import pkgutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
FILE = HERE.parent / "crates/contracts/src/contracts.json"
sys.path.insert(0, str(HERE / "hermes"))

from pydantic import BaseModel, ValidationError  # noqa: E402, F401
from pydantic_core import SchemaValidator  # noqa: E402

#: The modules with models that are not in the package of the contracts.
OTHERS = ("gateway.pool_claim.http",)
#: The limits of a value, as they are in the schema of pydantic.
LIMITS = ("min_length", "max_length", "pattern", "ge", "le")


def name_of(cls):
    return f"{cls.__module__}:{cls.__qualname__}"


def models():
    """All models of the gateway, with the ones that the package of the contracts defines first."""
    package = importlib.import_module("tui_gateway.contracts")
    for module in pkgutil.iter_modules(package.__path__):
        importlib.import_module(f"tui_gateway.contracts.{module.name}")
    for module in OTHERS:
        importlib.import_module(module)

    def under(cls):
        for one in cls.__subclasses__():
            yield one
            yield from under(one)
    return [one for one in dict.fromkeys(under(BaseModel)) if one.__module__.startswith(("gateway.", "tui_gateway."))]


class Shapes:
    def __init__(self):
        self.shapes = {}
        self.places = {}

    def value(self, value):
        """The default of a field."""
        if isinstance(value, enum.Enum):
            return {"$member": [name_of(type(value)), value.value]}
        assert value is None or isinstance(value, (str, int, float, list, dict)), value
        return value

    def label(self, schema):
        """The word for one choice of a union in the place of an error."""
        return schema["cls"].__name__ if schema["type"] == "model" else SchemaValidator(schema).title

    def kind(self, schema):
        kind = schema["type"]
        if kind == "definitions":
            for one in schema["definitions"]:
                self.places[one["ref"]] = one
            return self.kind(schema["schema"])
        if kind == "definition-ref":
            return self.kind(self.places[schema["schema_ref"]])
        if kind in ("any", "none", "bool", "str", "int", "float"):
            return {"is": kind} | {limit: schema[limit] for limit in LIMITS if limit in schema}
        if kind == "nullable":
            return {"is": "maybe", "of": self.kind(schema["schema"])}
        if kind == "list":
            of = self.kind(schema.get("items_schema", {"type": "any"}))
            return {"is": "list", "of": of} | {limit: schema[limit] for limit in LIMITS if limit in schema}
        if kind == "dict":
            of = [self.kind(schema["keys_schema"]), self.kind(schema["values_schema"])]
            return {"is": "dict", "of": of} | {limit: schema[limit] for limit in LIMITS if limit in schema}
        if kind == "literal":
            return {"is": "literal", "values": [self.value(one) for one in schema["expected"]]}
        if kind == "enum":
            return {"is": "enum", "name": name_of(schema["cls"]), "values": [one.value for one in schema["members"]]}
        if kind == "union":
            assert "mode" not in schema and not any(isinstance(one, tuple) for one in schema["choices"])
            return {"is": "union", "of": [[self.label(one), self.kind(one)] for one in schema["choices"]]}
        if kind == "tagged-union":
            of = [[word, self.kind(one)] for word, one in schema["choices"].items()]
            return {"is": "tagged", "by": schema["discriminator"], "of": of}
        if kind == "function-after":
            # A validator of a model runs after the model itself, so it belongs to its shape.
            function, kind = schema["function"]["function"], self.kind(schema["schema"])
            self.shapes[kind["name"]]["after"] = f"{function.__module__}:{function.__qualname__}"
            return kind
        assert kind in ("model", "dataclass"), schema
        return {"is": "model", "name": self.model(schema)}

    def model(self, schema):
        name = name_of(schema["cls"])
        if name in self.shapes:
            return name
        shape = self.shapes[name] = {}
        config = schema.get("config", {})
        inner = schema["schema"]
        if schema["type"] == "dataclass":
            shape["record"] = True
            fields = {field["name"]: field for field in inner["fields"]}
        elif schema["root_model"]:
            shape["root"] = self.kind(inner)
            return name
        else:
            fields = inner["fields"]
        if (extra := config.get("extra_fields_behavior", "ignore")) != "ignore":
            shape["extra"] = extra
        if config.get("validate_by_name"):
            shape["by_name"] = True
        if config.get("from_attributes"):
            shape["attributes"] = True
        shape["fields"] = [self.field(key, field, config) for key, field in fields.items()]
        return name

    def field(self, name, field, config):
        inner, entry = field["schema"], {"name": name}
        if alias := field.get("validation_alias"):
            assert field["serialization_alias"] == alias
            entry["alias"] = alias
        if field.get("serialization_exclude"):
            entry["hidden"] = True
        if inner["type"] == "default":
            if factory := inner.get("default_factory"):
                made = factory()
                entry["default"] = {"$new": name_of(factory)} if isinstance(made, BaseModel) else self.value(made)
            else:
                entry["default"] = self.value(inner["default"])
            inner = inner["schema"]
        return entry | {"kind": self.kind(inner)}


def shapes():
    result = Shapes()
    for model in models():
        model.model_rebuild(force=True)
        schema = model.__pydantic_core_schema__
        kind = result.kind(schema)
        assert kind == {"is": "model", "name": name_of(model)}, (model, kind)
    return dict(sorted(result.shapes.items()))


if __name__ == "__main__":
    text = json.dumps(shapes(), separators=(",", ":"), ensure_ascii=False) + "\n"
    if "--write" in sys.argv[1:]:
        FILE.write_text(text)
    elif not FILE.exists() or FILE.read_text() != text:
        sys.exit("crates/contracts/src/contracts.json is old: run test-kit/contracts.py --write")
