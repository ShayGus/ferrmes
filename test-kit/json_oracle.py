"""What Python makes of each file of the JSONTestSuite, for the JSON type of `crates/types`.

    python json_oracle.py FOLDER > FOLDER/answers.json
"""

import json
import sys
import threading
from pathlib import Path


def answer(data: bytes) -> dict[str, str]:
    """`json.dumps(json.loads(data))`, or the name that the Rust type has for the error."""
    try:
        return {"text": json.dumps(json.loads(data))}
    except json.JSONDecodeError:
        return {"error": "Syntax"}
    except UnicodeDecodeError:
        return {"error": "NotText"}
    except ValueError:  # more digits than `sys.get_int_max_str_digits()`
        return {"error": "TooManyDigits"}


def main() -> None:
    folder = Path(sys.argv[1])
    files = sorted(folder.glob("test_*/*.json"))
    answers = {file.relative_to(folder).as_posix(): answer(file.read_bytes()) for file in files}
    print(json.dumps(answers, indent=1))


# Two files have 50,000 and 100,000 open brackets. The normal stack of Python is too small to find their fault.
# The Rust type has no limit of levels, and the owner of the project allows that.
threading.stack_size(1 << 30)
threading.Thread(target=main).start()
