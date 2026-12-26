---
description: Compile a Linux/400 CL source file into a native program
---
# Compile a CL program

[Build the compiler and runtime](build_toolchain.md). From the repository
root, set `SOURCE` to a trusted CL source and `OUTPUT` to a new file in a
private directory on a filesystem that supports user attributes.

```sh
L400_LIB_PATH="$PWD/target/release" ./target/release/clc --input "$SOURCE" --output "$OUTPUT"
```

Use the actual release directory for a custom build target. Compiling a
local file does not exercise the authenticated service or an installed job.
