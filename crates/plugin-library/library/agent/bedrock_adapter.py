# Copied from Hermes Agent v1.0.8, file agent/bedrock_adapter.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""AWS Bedrock Converse API adapter (boto3, optional dependency).

Works without API keys via the AWS credential chain, cross-region inference profiles, guardrails and
control-plane model discovery. OpenAI-format messages/tools are converted to Converse on the way in
and responses normalized back to OpenAI-shaped objects.
"""

BEDROCK_DEFAULT_CONTEXT_LENGTH = 128_000  # unknown Bedrock models

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
