# Copied from Hermes Agent v1.0.8, file providers/model.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Model declarations lower into the registry's native profile before discovery captures them."""

from argparse import Namespace
from collections.abc import Callable
from dataclasses import dataclass
from typing import Protocol, TypedDict, Unpack


@dataclass(frozen=True, slots=True)
class ApiEndpoint:
    """An OpenAI-compatible endpoint. The host resolves credentials from the named keys."""

    base_url: str
    env_vars: tuple[str, ...]


class Completions(Protocol):
    def create(self, **kwargs: object) -> object: ...


class Chat(Protocol):
    @property
    def completions(self) -> Completions: ...


class ProcessClient(Protocol):
    @property
    def chat(self) -> Chat: ...

    def close(self) -> None: ...


class ClientOptions(TypedDict, total=False):
    api_key: str | None
    base_url: str | None
    default_headers: dict[str, str] | None
    command: str | None
    args: list[str] | None
    acp_command: str | None
    acp_args: list[str] | None
    acp_cwd: str | None


class ClientFactory(Protocol):
    def __call__(self, **kwargs: Unpack[ClientOptions]) -> ProcessClient: ...


@dataclass(frozen=True, slots=True)
class ExternalProcess:
    """A CLI transport. Command and argument overrides are resolved by the host at launch."""

    command: str
    args: tuple[str, ...] = ()
    command_env_vars: tuple[str, ...] = ()
    args_env_var: str = ""
    login_args: tuple[str, ...] = ()
    login_dir_env_var: str = ""
    auth_handler: Callable[[str, Namespace], bool] | None = None
    client: ClientFactory | None = None

    def __post_init__(self) -> None:
        if not self.command.strip():
            raise ValueError("An external process needs a command")
        if self.login_dir_env_var and self.client is None:
            raise ValueError("Multiple accounts require an account-aware client factory")
        if self.login_dir_env_var and not (self.login_args and self.auth_handler):
            raise ValueError("Multiple accounts require login_args and an auth_handler")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
