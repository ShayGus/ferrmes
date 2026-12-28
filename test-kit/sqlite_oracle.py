"""Writes the names of the SQL functions and of the table modules that the SQLite of this Python has, as JSON.

Run it with the Python of a Hermes environment. See test-kit/README.md, "Answers for the loader for plugins".
"""

import json
import sqlite3

database = sqlite3.connect(":memory:")
names = lambda pragma: [name for (name,) in database.execute(f"SELECT DISTINCT name FROM {pragma} ORDER BY name")]
print(json.dumps({"version": sqlite3.sqlite_version, "functions": names("pragma_function_list"),
                  "modules": names("pragma_module_list")}, indent=1))
