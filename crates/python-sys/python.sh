#!/bin/sh
# Runs the Python that crates/python-sys builds for. uv downloads it once. See https://docs.astral.sh/uv.
# crates/program-folder copies this Python into the folder of the program. One from the system cannot move.
exec uv run --quiet --no-project --no-config --managed-python --python 3.14.9 python "$@"
