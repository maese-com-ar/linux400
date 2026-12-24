"""Command catalog contract shared by the runtime qualification scripts."""
from contextlib import contextmanager
from functools import lru_cache
import os
from pathlib import Path
import re


SCHEMA_ATTR = "user.l400.cmd.schema"


def parse_command_schema(source: str) -> bytes:
    declarations = re.findall(
        r"^pub const COMMAND_METADATA_SCHEMA_VERSION: u32 = (.*);$", source, re.MULTILINE
    )
    if (len(declarations) != 1 or not re.fullmatch(r"[1-9][0-9]*", declarations[0])
            or int(declarations[0]) > 0xFFFF_FFFF):
        raise ValueError("Expected one positive u32 COMMAND_METADATA_SCHEMA_VERSION in cmd.rs")
    return declarations[0].encode("ascii")


@lru_cache(maxsize=1)
def command_schema() -> bytes:
    """Check against the source being qualified, independently of bootstrap output."""
    source = Path(__file__).resolve().parents[2] / "libl400/src/cmd.rs"
    return parse_command_schema(source.read_text(encoding="utf-8"))


@contextmanager
def stale_command_schema(command: Path, stale: bytes):
    """Inject a stale version into a private fixture and restore the exact original."""
    original = os.getxattr(command, SCHEMA_ATTR)
    if original != command_schema() or original == stale:
        raise AssertionError(f"Invalid schema fixture for {command}: original={original!r}, stale={stale!r}")
    os.setxattr(command, SCHEMA_ATTR, stale)
    try:
        yield
        if os.getxattr(command, SCHEMA_ATTR) != stale:
            raise AssertionError(f"Command schema unexpectedly changed for {command}")
    finally:
        os.setxattr(command, SCHEMA_ATTR, original)
