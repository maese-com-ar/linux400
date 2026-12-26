"""Resolve the generated RPG module and its Rust dependencies for ELF checks."""

import json
from pathlib import Path
import subprocess


NATIVE = Path("rpg_frontend/native_example/Cargo.toml")
FRONTEND = Path("rpg_frontend/Cargo.toml")


def build(manifest, *selection, commands=None):
    command = ["cargo", "build", "--locked", "--offline", "--manifest-path",
               str(manifest), *selection, "--message-format=json-render-diagnostics"]
    if commands is not None:
        commands.append(command)
    output = subprocess.check_output(command, text=True)
    return [json.loads(line) for line in output.splitlines()]


def one(values, label):
    matches = list(values)
    if len(matches) != 1:
        raise ValueError(f"Expected one {label} from Cargo, found {len(matches)}")
    return matches[0]


def artifact(target, filename):
    path = Path(filename).resolve(strict=True)
    if not path.is_file() or not path.is_relative_to(target.resolve(strict=True)):
        raise ValueError(f"Expected a Cargo output in the private target directory: {path}")
    return path


def selected(messages, manifest, name):
    return one((m for m in messages if m["reason"] == "compiler-artifact"
                and m["target"]["name"] == name
                and Path(m["manifest_path"]).resolve() == manifest.resolve()), name)


def generated_module(target, commands=None):
    # Build the same example used to prepare the records. A second profile,
    # feature set or stale directory can have a different records.rs.
    messages = build(NATIVE, "--example", "cobol_records", commands=commands)
    producer = selected(messages, NATIVE, "cobol_records")
    directory = one((m["out_dir"] for m in messages if m["reason"] == "build-script-executed"
                     and m["package_id"] == producer["package_id"]), "native RPG build script output")
    return artifact(target, Path(directory) / "records.rs")


def object_command(target, output, commands):
    module = generated_module(target, commands)
    # Use the target library, independent of the build script's host variant.
    messages = build(FRONTEND, "--lib", commands=commands)
    frontend = selected(messages, FRONTEND, "l400_rpg_frontend")
    library = one((f for f in frontend["filenames"] if f.endswith(".rlib")), "frontend rlib")
    command = ["rustc", "--edition=2024", "--crate-type=lib", "--crate-name=observed_rpg",
               "--emit=obj", str(module), "--extern", f"l400_rpg_frontend={artifact(target, library)}"]
    directories = {artifact(target, f).parent for m in messages
                   if m["reason"] == "compiler-artifact" and m is not frontend
                   for f in m["filenames"] if f.endswith((".rlib", ".so"))}
    for directory in sorted(directories):
        command.extend(["-L", f"dependency={directory}"])
    command.extend(["-o", str(output)])
    return module, command
