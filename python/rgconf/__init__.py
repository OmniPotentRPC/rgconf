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
    "catalog",
    "profile_defaults",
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


def _raise_abi_error(lib, out, fallback: str) -> None:
    lib.rgconf_last_error.restype = ctypes.c_char_p
    err = lib.rgconf_last_error()
    message = err.decode() if err else fallback
    if out:
        lib.rgconf_free(out)
    raise ValueError(message)


def abi_version() -> int:
    try:
        from rgconf._core import abi_version as native
    except ImportError:
        pass
    else:
        return native()
    lib = _load_c_abi()
    if lib is None:
        raise RuntimeError("neither rgconf._core nor librgconf_c_abi is available")
    lib.rgconf_abi_version.restype = ctypes.c_uint32
    return int(lib.rgconf_abi_version())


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
    cite("rgconf_software")
    if isinstance(argv, (str, bytes)):
        raise TypeError("argv must be a list or tuple of str")
    args_list = list(argv)
    encoded_args = [_encode_c_str(arg, "argv") for arg in args_list]
    try:
        from rgconf import _core
    except ImportError:
        pass
    else:
        return json.loads(_core.resolve_toml_with_cli_json(profile, text, args_list, path))
    lib = _load_c_abi()
    if lib is None:
        raise RuntimeError("neither rgconf._core nor librgconf_c_abi is available")
    c_argv_type = ctypes.c_char_p * len(encoded_args)
    c_argv = c_argv_type(*encoded_args)
    lib.rgconf_resolve_toml_with_cli_json.argtypes = [
        ctypes.c_char_p,
        ctypes.c_char_p,
        ctypes.c_char_p,
        ctypes.c_int,
        ctypes.POINTER(ctypes.c_char_p),
        ctypes.POINTER(ctypes.c_char_p),
    ]
    lib.rgconf_resolve_toml_with_cli_json.restype = ctypes.c_int
    lib.rgconf_free.argtypes = [ctypes.c_char_p]
    out = ctypes.c_char_p()
    code = lib.rgconf_resolve_toml_with_cli_json(
        _encode_c_str(profile, "profile"),
        _encode_c_str(text, "text"),
        _encode_c_str(path, "path"),
        len(encoded_args),
        c_argv if encoded_args else None,
        ctypes.byref(out),
    )
    if code != 0 or not out:
        _raise_abi_error(lib, out, "resolve_toml_with_cli failed")
    try:
        return json.loads(out.value.decode())
    finally:
        if out:
            lib.rgconf_free(out)


def resolve_json_fields(profile: str, text: str, path: str = "stdin.json") -> dict:
    """Return validated JSON configuration, keyed by canonical parameter name."""
    return json.loads(_resolve("resolve_json_fields_json", profile, text, path))


def catalog() -> dict:
    """Return the complete schema-derived parameter catalog."""
    try:
        from rgconf import _core
    except ImportError:
        pass
    else:
        return json.loads(_core.catalog_json())
    lib = _load_c_abi()
    if lib is None:
        raise RuntimeError("neither rgconf._core nor librgconf_c_abi is available")
    lib.rgconf_catalog_json.argtypes = [ctypes.POINTER(ctypes.c_char_p)]
    lib.rgconf_catalog_json.restype = ctypes.c_int
    lib.rgconf_free.argtypes = [ctypes.c_char_p]
    out = ctypes.c_char_p()
    code = lib.rgconf_catalog_json(ctypes.byref(out))
    if code != 0 or not out:
        _raise_abi_error(lib, out, "catalog failed")
    try:
        return json.loads(out.value.decode())
    finally:
        if out:
            lib.rgconf_free(out)


def profile_defaults(profile: str) -> dict:
    """Return resolved default values for a named compatibility profile."""
    try:
        from rgconf import _core
    except ImportError:
        pass
    else:
        return json.loads(_core.profile_defaults_json(profile))
    lib = _load_c_abi()
    if lib is None:
        raise RuntimeError("neither rgconf._core nor librgconf_c_abi is available")
    lib.rgconf_profile_defaults_json.argtypes = [
        ctypes.c_char_p,
        ctypes.POINTER(ctypes.c_char_p),
    ]
    lib.rgconf_profile_defaults_json.restype = ctypes.c_int
    lib.rgconf_free.argtypes = [ctypes.c_char_p]
    out = ctypes.c_char_p()
    code = lib.rgconf_profile_defaults_json(_encode_c_str(profile, "profile"), ctypes.byref(out))
    if code != 0 or not out:
        _raise_abi_error(lib, out, "profile defaults failed")
    try:
        return json.loads(out.value.decode())
    finally:
        if out:
            lib.rgconf_free(out)


def resolve_lineb_ini_fields(profile: str, text: str, path: str = "stdin.ini") -> dict:
    """Return typed LI search fields from a host INI, including profile defaults."""
    return json.loads(_resolve("resolve_lineb_ini_fields_json", profile, text, path))


def _resolve(function, profile, text, path):
    cite("rgconf_software")
    try:
        from rgconf import _core
    except ImportError:
        pass
    else:
        return getattr(_core, function)(profile, text, path)
    lib = _load_c_abi()
    if lib is None:
        raise RuntimeError("neither rgconf._core nor librgconf_c_abi is available")
    native = getattr(lib, "rgconf_" + function)
    native.argtypes = [
        ctypes.c_char_p,
        ctypes.c_char_p,
        ctypes.c_char_p,
        ctypes.POINTER(ctypes.c_char_p),
    ]
    native.restype = ctypes.c_int
    lib.rgconf_free.argtypes = [ctypes.c_char_p]
    out = ctypes.c_char_p()
    code = native(
        _encode_c_str(profile, "profile"),
        _encode_c_str(text, "text"),
        _encode_c_str(path, "path"),
        ctypes.byref(out),
    )
    if code != 0 or not out:
        _raise_abi_error(lib, out, "resolve failed")
    try:
        return out.value.decode()
    finally:
        if out:
            lib.rgconf_free(out)
