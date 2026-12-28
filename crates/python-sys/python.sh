#!/bin/sh
# Runs the Python that crates/python-sys builds for. uv downloads it once. See https://docs.astral.sh/uv.
exec uv run --quiet --no-project --no-config --python 3.14.6 python "$@"
