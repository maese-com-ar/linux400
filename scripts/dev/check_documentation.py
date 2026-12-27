"""Verify the published Markdown and the command reference against the working tree."""
import argparse
import base64
from collections import Counter
from pathlib import Path
import re
import subprocess
import tempfile
from urllib.parse import unquote, urlsplit
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[2]
MATRIX = ROOT / "wiki/COMMAND_MATRIX.md"
MARK = "<!-- generated from cmd.rs -->"
BRAND = "Waimanu Linux® distribution"
TRADEMARK = "Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries."
LOGO = Path("branding/waimanu-linux.svg")
# The interface guide uses the same metadata as the job, without linking the runtime.
PROBE = """
mod cmd;
fn main() {
    println!("{}", cmd::COMMAND_METADATA_SCHEMA_VERSION);
    for base in cmd::COMMAND_METADATA {
        let job = cmd::runtime_command_metadata(base.name).unwrap();
        let names = |required| job.parameters.iter()
            .filter(|p| p.required == required).map(|p| p.name)
            .collect::<Vec<_>>().join(" ");
        println!("{}\\t{}\\t{}\\t{}\\t{}", job.name, job.linux400_level(),
                 if job == *base { "-" } else { "Job" }, names(true), names(false));
    }
}
"""
# Keep historical platform names out of public-facing prose, including URLs.
OLD_NAMES = re.compile(r"ibm|(?:as|os)[ /_-]?400|iseries|\bi5/os\b|\bdb2\b|\bsystem i\b|"
                       r"megasync|megacmd|mega\.(?:io|nz)\b", re.I)


def command_reference():
    with tempfile.TemporaryDirectory() as tmp:
        probe = Path(tmp) / "commands"
        subprocess.run(["rustc", "--edition=2024", "-Aunused", "--crate-name", "commands",
                        "-o", probe, "-"], cwd=ROOT / "libl400/src", input=PROBE, text=True, check=True)
        schema, *lines = subprocess.check_output([probe], text=True).splitlines()
    rows = sorted(line.split("\t") for line in lines)
    if not rows or len({row[0] for row in rows}) != len(rows):
        raise ValueError("Empty or duplicate command catalog")
    counts = Counter(row[1] for row in rows)
    levels = ", ".join(f"{level} ({counts[level]})" for level in sorted(counts))
    table = [f"## Schema {schema}", "", f"{len(rows)} commands. {levels}.", "",
             "| Command | Level | Override | Required | Optional |", "| --- | --- | --- | --- | --- |"]
    for name, level, override, required, optional in rows:
        table.append(f"| `{name}` | {level} | {override} | {required or '-'} | {optional or '-'} |")
    return "\n".join(table) + "\n"


def check_branding(path, body):
    # Preserve literal boot menu labels as they appear on the console.
    prose = re.sub(r"`[^`\n]+`", "", body)
    if BRAND not in "\n".join(body.splitlines()[:8]):
        yield f"{path.relative_to(ROOT)}: missing prominent distribution name"
    if re.search(r"Waimanu Linux(?!® distribution\b)", prose, re.I):
        yield f"{path.relative_to(ROOT)}: use {BRAND} in prose"
    if body.count(TRADEMARK) != 1 or not body.rstrip().endswith("\n\n" + TRADEMARK):
        yield f"{path.relative_to(ROOT)}: missing or duplicate final trademark notice"
    if path == ROOT / "README.md" and f'src="{LOGO.as_posix()}"' not in body:
        yield f"README.md: use {LOGO} for the publication logo"


def check_logo():
    svg = ET.parse(ROOT / LOGO).getroot()
    ns = "{http://www.w3.org/2000/svg}"
    href = "{http://www.w3.org/1999/xlink}href"
    original = (ROOT / LOGO.with_suffix(".png")).read_bytes()
    data = "data:image/png;base64," + base64.b64encode(original).decode("ascii")
    if ([node.tag for node in svg] != [ns + tag for tag in ("title", "desc", "image", "text")]
            or svg[0].text != BRAND or svg[1].text != TRADEMARK
            or svg[2].get(href) != data or svg[3].text != "®"
            or (svg[3].get("x"), svg[3].get("y")) != ("576", "923")):
        yield f"{LOGO}: expected the original image, registered mark and attribution"


def files():
    names = subprocess.check_output(["git", "ls-files", "-z", "--cached", "--others",
                                     "--exclude-standard", "--", "*.md", ".antigravityrules"],
                                    cwd=ROOT).decode().split("\0")
    return sorted({ROOT / name for name in names if name and (ROOT / name).is_file()})


def headings(text):
    anchors = set()
    for title in re.findall(r"^#{1,6} (.+)$", text, re.M):
        base = re.sub(r"[^\w -]", "", title.lower()).replace(" ", "-")
        slug, suffix = base, 0
        while slug in anchors:
            suffix += 1
            slug = f"{base}-{suffix}"
        anchors.add(slug)
    return anchors


def check_links(path, body, anchors, wiki_links):
    fenced = False
    for number, line in enumerate(body.splitlines(), 1):
        if line.lstrip().startswith(("```", "~~~")):
            fenced = not fenced
            continue
        if fenced:
            continue
        for target in re.findall(r"\]\(([^)\s]+)\)", re.sub(r"`[^`]*`", "", line)):
            url = urlsplit(target)
            if (url.hostname == "github.com" and
                    re.match(r"^/maese-com-ar/linux400/(?:wiki|(?:blob|tree)/main)(?:/|$)", url.path)):
                yield f"{path.relative_to(ROOT)}:{number}: use a relative repository link for {target}"
                continue
            if url.scheme in ("http", "https", "mailto"):
                continue
            dest = (path.parent / unquote(url.path)).resolve() if url.path else path
            fragment = unquote(url.fragment)
            if (not dest.is_relative_to(ROOT) or not dest.exists()
                    or (fragment and dest in anchors and fragment not in anchors[dest])):
                yield f"{path.relative_to(ROOT)}:{number}: broken link {target}"
            elif path in wiki_links and dest in wiki_links:
                wiki_links[path].add(dest)
    if fenced:
        yield f"{path.relative_to(ROOT)}: unclosed code block"


def check_examples(path, body):
    # Syntax only. An example can install a system or publish a release.
    for block in re.finditer(r"^```(?:sh|bash|shell) *\n(.*?)^```", body, re.M | re.S):
        check = subprocess.run(["bash", "--noprofile", "--norc", "-n"], input=block[1],
                               text=True, capture_output=True)
        if check.returncode:
            number = body.count("\n", 0, block.start()) + 1
            yield f"{path.relative_to(ROOT)}:{number}: {check.stderr.strip()}"
    for ref in re.findall(r"(?<![:\w-])(?:scripts/(?:test|build|dev|runtime)|libl400/src|wiki/plan)"
                          r"/[\w/.-]+\.(?:py|md|sh|h|rs|json|tsv)\b", body):
        if not (ROOT / ref).is_file():
            yield f"{path.relative_to(ROOT)}: missing file in example {ref}"


def check_traceability(pages):
    plan = ROOT / "wiki/plan"
    expected = {f"{prefix}{n:02}" for prefix, count in (("R", 15), ("N", 8))
                for n in range(1, count + 1)}
    for name in ("requirements.md", "verification_matrix.md"):
        rows = re.findall(r"^\| ([RN]\d\d) \|", pages[plan / name], re.M)
        if set(rows) != expected or len(rows) != len(expected):
            yield f"{name}: expected exactly one row for each of R01–R15 and N01–N08"
    cases = set(re.findall(r"^\| (A\d\d) \|", pages[plan / "gates/exercises.md"], re.M))
    mapped = set(re.findall(r"\bA\d\d\b", pages[plan / "requirements.md"]))
    if mapped != cases:
        yield "User exercises and acceptance requirements disagree"


def check_wiki(pages, wiki_links):
    home = ROOT / "wiki/Home.md"
    if home not in wiki_links or len({p.stem.casefold() for p in wiki_links}) != len(wiki_links):
        yield "Wiki needs a Home page and unique page names."
    if any(p.is_relative_to(ROOT / "docs") for p in pages):
        yield "Keep manuals in wiki/ only."
    reached = set()
    pending = [home] if home in wiki_links else []
    while pending:
        page = pending.pop()
        if page not in reached:
            reached.add(page)
            pending.extend(wiki_links[page] - reached)
    for page in sorted(wiki_links.keys() - reached):
        yield f"{page.relative_to(ROOT)}: unreachable from wiki/Home.md"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--update-commands", action="store_true", help="Rewrite the generated catalog table")
    args = parser.parse_args()
    current = MATRIX.read_text()
    if current.count(MARK) != 1:
        raise ValueError("Missing or duplicated command table marker")
    expected = current.split(MARK)[0] + MARK + "\n\n" + command_reference() + "\n" + TRADEMARK + "\n"
    issues = list(check_logo())
    if current != expected:
        if args.update_commands:
            MATRIX.write_text(expected)
        else:
            issues.append("Command matrix differs from Rust metadata. Run with --update-commands.")
    pages = {path: path.read_text() for path in files()}
    issues.extend(check_traceability(pages))
    anchors = {path: headings(text) for path, text in pages.items()}
    wiki_links = {p: set() for p in pages if p.is_relative_to(ROOT / "wiki")}
    for path, body in pages.items():
        if not body.startswith(("# ", "---\n")):
            issues.append(f"{path.relative_to(ROOT)}: missing title or front matter")
        if match := OLD_NAMES.search(body):
            number = body.count("\n", 0, match.start()) + 1
            issues.append(f"{path.relative_to(ROOT)}:{number}: obsolete product name")
        issues.extend(check_branding(path, body))
        issues.extend(check_links(path, body, anchors, wiki_links))
        issues.extend(check_examples(path, body))
    issues.extend(check_wiki(pages, wiki_links))
    if issues:
        raise SystemExit("\n".join(issues))
    print(f"Checked {len(pages)} documents and the compiled command catalog.")


if __name__ == "__main__":
    main()
