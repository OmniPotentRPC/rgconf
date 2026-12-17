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
    target = os.environ.get("CARGO_TARGET_DIR", target)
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
    if sys.platform.startswith("linux"):
        rustc_args.append(f"-Clink-arg=-Wl,-soname,{shared_name}")
    elif sys.platform == "darwin":
        rustc_args.append(f"-Clink-arg=-Wl,-install_name,@rpath/{shared_name}")
    command.extend(["--", *rustc_args])
    subprocess.run(command, check=True, env=env)
    built = Path(target) / profile
    shutil.copy2(built / shared_name, out_shared)
    shutil.copy2(built / static_name, out_static)


if __name__ == "__main__":
    main()
