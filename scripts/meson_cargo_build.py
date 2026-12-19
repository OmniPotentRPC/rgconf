# Copyright 2023--present rgconf developers
"""Build the rgconf C ABI with cargo and copy the shared and static libraries."""

import os
import shutil
import subprocess
import sys
from pathlib import Path


def main() -> None:
    cargo, source, target, profile, shared_name, static_name, out_shared, out_static = sys.argv[1:9]
    linker_key = sys.argv[9] if len(sys.argv) > 9 else "-"
    linker = sys.argv[10] if len(sys.argv) > 10 else "-"
    link_style = sys.argv[11] if len(sys.argv) > 11 else "elf"
    install_name = sys.argv[12] if len(sys.argv) > 12 else "-"
    target = os.environ.get("CARGO_TARGET_DIR", target)
    target_path = Path(target)
    if not target_path.is_absolute():
        target_path = (Path(source) / target_path).resolve()
    target = str(target_path)
    env = os.environ.copy()
    if linker_key != "-" and linker != "-" and linker_key not in env:
        env[linker_key] = linker
    command = [
        cargo,
        "rustc",
        "--locked",
        "-p",
        "rgconf-c-abi",
        "--lib",
        "--manifest-path",
        str(Path(source) / "Cargo.toml"),
        "--target-dir",
        target,
    ]
    if profile == "release":
        command.append("--release")
    rustc_args = ["--crate-type=cdylib", "--crate-type=staticlib"]
    if link_style == "elf":
        rustc_args.append(f"-Clink-arg=-Wl,-soname,{shared_name}")
    elif link_style == "macho":
        ident = install_name if install_name not in ("", "-") else f"@rpath/{shared_name}"
        rustc_args.append(f"-Clink-arg=-Wl,-install_name,{ident}")
    command.extend(["--", *rustc_args])
    # rustup selects rust-toolchain.toml from the process cwd, not from
    # --manifest-path. Meson runs this script in the build tree, which is
    # outside the source tree for out-of-tree setups, so an older default
    # toolchain (below the workspace MSRV) is used and cargo fails.
    subprocess.run(command, check=True, env=env, cwd=source)
    triple = os.environ.get("CARGO_BUILD_TARGET", "").strip()
    built = Path(target) / triple / profile if triple else Path(target) / profile
    if not (built / shared_name).is_file() or not (built / static_name).is_file():
        raise SystemExit("missing cargo outputs under " + str(built))
    shutil.copy2(built / shared_name, out_shared)
    shutil.copy2(built / static_name, out_static)


if __name__ == "__main__":
    main()
