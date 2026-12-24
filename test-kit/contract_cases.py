"""Writes the test cases of crates/contracts: messages with good and wrong values, and what pydantic says about them.

usage: test-kit/venv/bin/python test-kit/contract_cases.py
"""
import json
import random
import sys
from pathlib import Path

import contracts

FILE = contracts.FILE.parent.parent / "tests/cases.json"
#: Values that no field or only some fields take.
WRONG = [None, True, False, 0, 1, 2, -1, 1.0, 1.5, "", "1", "1.0", " 7 ", "1_0", "x", "yes", "true", [], [1], ["a"], {}, {"a": 1},
         {"type": "zz"}, "a" * 100]


def value(kind, shapes, chance, depth=0):
    """A value for this kind, now and then a wrong one."""
    if chance.random() < 0.04:
        return chance.choice(WRONG)
    match kind["is"]:
        case "any":
            return chance.choice([None, 1, "a", [1], {"a": None}])
        case "none":
            return None
        case "bool":
            return chance.choice([True, False, True, False, 1, "no"])
        case "str":
            if "pattern" in kind:
                return chance.choice(["abc", "0" * 32, "01ARZ3NDEKTSV4RRFFQ69G5FAV", "a b"])
            return chance.choice(["a", "ü text", "7", "2026-12-24T10:00:00Z"])
        case "int":
            return chance.choice([1, 5, 1000, "12", 3.0])
        case "float":
            return chance.choice([1.5, 2, 0.0, "2.5"])
        case "maybe":
            return None if chance.random() < 0.3 else value(kind["of"], shapes, chance, depth)
        case "list":
            return [value(kind["of"], shapes, chance, depth + 1) for _ in range(chance.choice([0, 1, 2]))]
        case "dict":
            return {str(value(kind["of"][0], shapes, chance, depth)): value(kind["of"][1], shapes, chance, depth + 1)
                    for _ in range(chance.choice([0, 1, 2]))}
        case "literal" | "enum":
            return chance.choice(kind["values"])
        case "union" | "tagged":
            return value(chance.choice(kind["of"])[1], shapes, chance, depth)
        case "model":
            return message(shapes[kind["name"]], shapes, chance, depth + 1)


def message(shape, shapes, chance, depth=0):
    if "root" in shape:
        return value(shape["root"], shapes, chance, depth)
    result = {}
    for field in shape["fields"]:
        there = 0.97 if "default" not in field else 0.5 if depth < 4 else 0.1
        if chance.random() < there:
            name = field["name"] if shape.get("by_name") and chance.random() < 0.3 else field.get("alias", field["name"])
            result[name] = value(field["kind"], shapes, chance, depth)
    if chance.random() < 0.05:
        result["unknown"] = 1
    return result


def cases():
    chance = random.Random(1)
    models = contracts.models()
    shapes = contracts.shapes()
    for model in models:
        name = contracts.name_of(model)
        for _ in range(2):
            given = message(shapes[name], shapes, chance)
            case = [name, given]
            try:
                made = model.model_validate(given)
            except contracts.ValidationError as error:
                rows = [[one["type"], list(one["loc"]), one["msg"]] for one in error.errors()]
                case += [{"errors": rows, "text": str(error)}]
            else:
                case += [{"json": made.model_dump(mode="json"), "text": made.model_dump_json(exclude_none=True),
                          "alias": made.model_dump(mode="json", by_alias=True)}]
            yield case


if __name__ == "__main__":
    FILE.parent.mkdir(exist_ok=True)
    text = "[\n" + ",\n".join(json.dumps(case, ensure_ascii=False) for case in cases()) + "\n]\n"
    FILE.write_text(text)
    sys.stdout.write(f"{len(text) // 1024} KB\n")
