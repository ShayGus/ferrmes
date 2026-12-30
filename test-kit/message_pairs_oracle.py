"""Asks Hermes v1.0.8 which calls and results of a saved chat the model gets, for `src/gateway/turn.rs`.

    message_pairs_oracle.py HERMES CASES      prints CASES with new answers

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md). CASES is
`tests/gateway/hermes/message_pairs.json`. Each of its "cases" has a "chat", and this program writes what
`repair_message_sequence` leaves of it to "expected". To add a case, write it without one.
"""

import copy
import json
import sys
from pathlib import Path

HERMES, CASES = sys.argv[1], Path(sys.argv[2])
sys.path.insert(0, HERMES)

from session_rules.turns import repair_message_sequence

saved = json.loads(CASES.read_text())
for case in saved["cases"]:
    chat = copy.deepcopy(case["chat"])
    repair_message_sequence(None, chat)
    # The names with a line in front are notes of Hermes to itself.
    case["expected"] = [{name: value for name, value in message.items() if name[0] != "_"} for message in chat]
print(json.dumps(saved, ensure_ascii=False, indent=1))
