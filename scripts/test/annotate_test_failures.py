#!/usr/bin/env python3
"""Expose bounded Rust failure context as CI annotations; never change test status."""
from pathlib import Path
import re
import sys


def main():
    text = Path(sys.argv[1]).read_text(errors="replace")[-65536:]
    blocks = re.findall(r"---- ([^\n]+) stdout ----\n(.*?)(?=\n---- |\nfailures:|\ntest result:)", text, re.S)
    messages = [f"{name}\n{body}" for name, body in blocks]
    if not messages:
        messages = ["\n".join(line for line in text.splitlines() if line.startswith(("error", "test result: FAILED")))]
    for message in messages[:16]:
        message = message[:8192].replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
        print("::error title=Rust test failure::" + message)


if __name__ == "__main__":
    main()
