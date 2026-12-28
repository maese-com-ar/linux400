"""Build a self-contained F12 worksheet from the reviewed media and the QA guide."""
import base64
import hashlib
import json
from pathlib import Path
import re

from workday_review import COUNTS, FLAGS, TASKS, template, validate_candidate

GUIDE = Path(__file__).resolve().parents[2] / "wiki/plan/gates/exercises.md"
ASSETS = Path(__file__).with_name("workday_sheet")


def instructions(text):
    rows = {}
    for code, description in re.findall(r"^\| (A\d\d(?:-[a-z]+)?) \| ([^|\n]+) \|$", text, re.M):
        if code in rows or not description.strip():
            raise ValueError("Ambiguous workday exercise")
        rows[code] = description
    if set(rows) != set(TASKS):
        raise ValueError("Workday exercise list differs from the QA guide")
    return rows


def policy_hash(content):
    return "sha256-" + base64.b64encode(hashlib.sha256(content.encode()).digest()).decode("ascii")


def worksheet(candidate):
    validate_candidate(candidate)
    # Review, preview and JSON input can supply the same identifiers in different
    # orders. Keep the preview's exact bytes, including the embedded script hash.
    media = candidate["media_sha256"]
    identity = dict(version=candidate["version"], source_commit=candidate["source_commit"],
                    media_sha256=dict(full=media["full"], degraded=media["degraded"]))
    data = dict(blank=template(identity), roles=TASKS, flags=FLAGS, counts=COUNTS,
                directions=instructions(GUIDE.read_text(encoding="utf-8")))
    # Only the empty questionnaire and fixed instructions are included. No
    # review file paths, identity data, logs, credentials or observation files.
    payload = json.dumps(data, ensure_ascii=True, separators=(",", ":")).replace("<", "\\u003c")
    js = (ASSETS / "worksheet.js").read_text(encoding="utf-8")
    css = (ASSETS / "worksheet.css").read_text(encoding="utf-8")
    html = (ASSETS / "worksheet.html").read_text(encoding="utf-8")
    if js.count("/*FORM*/") != 1:
        raise ValueError("Unexpected worksheet script")
    js = js.replace("/*FORM*/", payload)
    for key, value in (("STYLE_HASH", policy_hash(css)), ("SCRIPT_HASH", policy_hash(js)),
                       ("CSS", css), ("JS", js)):
        marker = f"<!--{key}-->"
        if html.count(marker) != 1:
            raise ValueError("Unexpected worksheet template")
        html = html.replace(marker, value)
    return html
