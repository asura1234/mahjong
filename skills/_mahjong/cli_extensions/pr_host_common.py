"""Shared types for `pr_host`."""

from __future__ import annotations

from dataclasses import dataclass


class HostError(RuntimeError):
    """Raised when the hosting platform is unsupported, a CLI call fails, or output is invalid."""


@dataclass(frozen=True)
class Remote:
    host: str
    path: str
    url: str
