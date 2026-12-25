# Copyright 2023--present rgconf developers
"""Python bindings for rgconf.

The import prefers the PyO3 extension, the same layout rgmin and rgsaddle use
for ``_core``. A ctypes fallback talks to ``librgconf_c_abi`` when the
extension has not been installed yet.
"""

from __future__ import annotations

import ctypes
import json
import os
import sys
from pathlib import Path

from rgconf._citations import cite, enable_atexit_citations, get_citations, write_bibtex

if "pytest" not in sys.modules:
    enable_atexit_citations()

__all__ = [
    "resolve_ini",
    "resolve_ini_fields",
    "resolve_ini_detailed",
    "resolve_toml",
    "resolve_toml_fields",
    "resolve_toml_detailed",
    "resolve_toml_with_cli",
    "resolve_json_fields",
    "resolve_lineb_ini_fields",
    "resolve_lineb_sections",
    "catalog",
    "profile_defaults",
    "apply_edit",
    "abi_version",
    "cite",
    "get_citations",
    "write_bibtex",
]


def _load_c_abi():
    candidates = []
    env = os.environ.get("RGCONF_C_ABI")
    if env:
        candidates.append(Path(env))
    root = Path(__file__).resolve().parents[2]
    candidates.append(root / "target" / "debug" / "librgconf_c_abi.so")
    candidates.append(root / "target" / "release" / "librgconf_c_abi.so")
    for path in candidates:
        if path.is_file():
            return ctypes.CDLL(str(path))
    return None


def _encode_c_str(value: str, what: str) -> bytes:
    if not isinstance(value, str):
        raise TypeError(f"{what} must be a str")
    raw = value.encode("utf-8")
    if b"\0" in raw:
        raise ValueError(f"{what} contains an interior NUL byte")
    return raw


def _c_abi():
    lib = _load_c_abi()
    if lib is None:
        raise RuntimeError("neither rgconf._core nor librgconf_c_abi is available")
    lib.rgconf_abi_version.restype = ctypes.c_uint32
    lib.rgconf_last_error.restype = ctypes.c_char_p
    lib.rgconf_free.argtypes = [ctypes.c_char_p]
    return lib


def _call_c_abi(
    function: str, words: dict[str, str], argv: list[str] | None, checkpoint: bool | None
) -> str:
    """Call ``rgconf_<function>`` of the C ABI and return the text that it writes."""
    args = [ctypes.c_char_p(_encode_c_str(word, what)) for what, word in words.items()]
    if argv is not None:
        flags = [_encode_c_str(flag, "argv") for flag in argv]
        args += [ctypes.c_int(len(flags)), (ctypes.c_char_p * len(flags))(*flags)]
    if checkpoint is not None:
        args.append(ctypes.c_int(checkpoint))
    lib = _c_abi()
    out = ctypes.c_char_p()
    code = getattr(lib, "rgconf_" + function)(*args, ctypes.byref(out))
    try:
        if code != 0 or not out:
            err = lib.rgconf_last_error()
            raise ValueError(err.decode() if err else f"{function} failed")
        return out.value.decode()
    finally:
        if out:
            lib.rgconf_free(out)


def _call(
    function: str, argv: list[str] | None = None, checkpoint: bool | None = None, **words: str
) -> str:
    """The text of a function that the extension and the C ABI both have.

    The words are in the order of the C ABI, where ``argv`` or ``checkpoint`` follows them.
    """
    try:
        from rgconf import _core
    except ImportError:
        return _call_c_abi(function, words, argv, checkpoint)
    last = {"argv": argv, "checkpoint": checkpoint}
    last = {name: value for name, value in last.items() if value is not None}
    return getattr(_core, function)(**words, **last)


def _resolve(function: str, profile: str, text: str, path: str, argv: list[str] | None = None) -> str:
    cite("rgconf_software")
    return _call(function, argv, profile=profile, text=text, path=path)


def abi_version() -> int:
    try:
        from rgconf import _core
    except ImportError:
        return _c_abi().rgconf_abi_version()
    return _core.abi_version()


def resolve_ini(profile: str, text: str, path: str = "stdin.ini") -> str:
    return _resolve("resolve_ini", profile, text, path)


def resolve_ini_fields(profile: str, text: str, path: str = "stdin.ini") -> dict:
    """Return the validated configuration, keyed by canonical parameter name.

    Scalars retain their numeric, boolean or text types. Lists become Python
    lists and unset fields are None. Profile defaults are included.
    """
    return json.loads(_resolve("resolve_ini_fields_json", profile, text, path))


def resolve_ini_detailed(profile: str, text: str, path: str = "stdin.ini") -> dict:
    """Return detailed INI resolution with provenance per field."""
    return json.loads(_resolve("resolve_ini_detailed_json", profile, text, path))


def resolve_toml(profile: str, text: str, path: str = "stdin.toml") -> str:
    return _resolve("resolve_toml", profile, text, path)


def resolve_toml_fields(profile: str, text: str, path: str = "stdin.toml") -> dict:
    """Return validated TOML configuration, keyed by canonical parameter name."""
    return json.loads(_resolve("resolve_toml_fields_json", profile, text, path))


def resolve_toml_detailed(profile: str, text: str, path: str = "stdin.toml") -> dict:
    """Return detailed TOML resolution with provenance per field."""
    return json.loads(_resolve("resolve_toml_detailed_json", profile, text, path))


def resolve_toml_with_cli(
    profile: str,
    text: str,
    argv: list[str] | tuple[str, ...],
    path: str = "stdin.toml",
) -> dict:
    """Return detailed TOML resolution layered with CLI flag overrides."""
    if isinstance(argv, (str, bytes)):
        raise TypeError("argv must be a list or tuple of str")
    return json.loads(_resolve("resolve_toml_with_cli_json", profile, text, path, list(argv)))


def resolve_json_fields(profile: str, text: str, path: str = "stdin.json") -> dict:
    """Return validated JSON configuration, keyed by canonical parameter name."""
    return json.loads(_resolve("resolve_json_fields_json", profile, text, path))


def resolve_lineb_ini_fields(profile: str, text: str, path: str = "stdin.ini") -> dict:
    """Return typed LI search fields from a host INI, including profile defaults."""
    return json.loads(_resolve("resolve_lineb_ini_fields_json", profile, text, path))


def resolve_lineb_sections(profile: str, text: str, path: str = "stdin.json") -> dict:
    """Return typed LI search fields from the JSON sections of a host, with profile defaults."""
    return json.loads(_resolve("resolve_lineb_sections_json", profile, text, path))


def catalog() -> dict:
    """Return the complete schema-derived parameter catalog."""
    return json.loads(_call("catalog_json"))


def profile_defaults(profile: str) -> dict:
    """Return resolved default values for a named compatibility profile."""
    return json.loads(_call("profile_defaults_json", profile=profile))


def apply_edit(profile: str, key: str, value: str, *, checkpoint: bool = False) -> str:
    """Try one runtime edit on the defaults of a profile.

    Returns the parameter, its new value and the actions that the change needs. A restart
    from a ``checkpoint`` can change more parameters than a program that runs.
    """
    return _call("apply_edit", checkpoint=bool(checkpoint), profile=profile, key=key, value=value)
