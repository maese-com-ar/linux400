"""Oracle release jobs. A branch proposes a tag. Only a new signed tag publishes."""
from pathlib import Path
import hashlib
import json
import os
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from urllib.parse import urlencode
from channels import ALIASES, CHANNEL, IMAGE, OWNER, OWNER_ID, REPO, REPO_ID, parse_tag, retention
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "build"))
from release_version import versions

SOURCE = Path(__file__).resolve().parents[2]
INPUT = Path("/opt/waimanu-job/package")
FLOW = ".github/workflows/channels.yml"
WIP = "wip/cloud-f05-writers-2026-10-08"
LIMIT = 2_000_000_000


def require(ok, message):
    if not ok:
        raise ValueError(message)


def gh(*args):
    env = {k: os.environ[k] for k in ("PATH", "HOME", "GH_TOKEN")}
    return subprocess.check_output(["gh", *args], env=env, text=True, timeout=3600)


def api(resource, *args):
    return json.loads(gh("api", f"repos/{REPO}/{resource}", *args))


def file_hash(path):
    require(path.is_file() and not path.is_symlink() and 0 < path.stat().st_size <= LIMIT,
            f"Missing, unsafe or oversized file {path.name}")
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def verify_merge(branch, sha):
    require(branch in CHANNEL and re.fullmatch("[0-9a-f]{40}", sha), "Unknown branch or revision")
    head = api("git/ref/heads/" + branch)["object"]
    require(head["type"] == "commit" and head["sha"] == sha, "Release branch has advanced")
    commit = api("commits/" + sha)
    require(len(commit["parents"]) == 2 and commit["commit"]["verification"]["verified"],
            "Expected a verified two-parent merge")
    source = {"main": "testing", "testing": "develop", "develop": WIP}[branch]
    pulls = api(f"commits/{sha}/pulls")
    if not any(p.get("merge_commit_sha") == sha for p in pulls):
        query = urlencode(dict(state="closed", base=branch, head=REPO.split("/")[0] + ":" + source,
                               sort="updated", direction="desc", per_page=100))
        pulls = api("pulls?" + query)
    approved = [p for p in pulls if p["merged_at"] and p["merge_commit_sha"] == sha
                and p["base"]["ref"] == branch and p["head"]["ref"] == source
                and p["head"]["repo"] and p["head"]["repo"]["full_name"] == REPO
                and p["head"]["sha"] == commit["parents"][1]["sha"]]
    require(len(approved) == 1, "Unexpected promotion path")
    pr = api("pulls/" + str(approved[0]["number"]))
    require(pr["merged"] and pr["merged_by"]["id"] == OWNER_ID, "Unexpected merger")


def next_release(branch, base, label, existing):
    channel = CHANNEL[branch]
    if channel == "ga":
        result = parse_tag("v" + base)
    else:
        prefix = f"v{base}-{channel}."
        floor = parse_tag("v" + label).order[-1] if ("v" + label).startswith(prefix) else 1
        serial = max([floor, *[r.order[-1] + 1 for r in existing if r.tag.startswith(prefix)]])
        result = parse_tag(prefix + str(serial))
    retention(result, existing)
    return result


def coordinates(tags):
    return [parse_tag(t) for t in tags if t.startswith("v")]


def tags():
    return coordinates(gh("api", f"repos/{REPO}/tags?per_page=100", "--paginate",
                          "--jq", ".[].name").splitlines())


def signed_tag(release, sha, receipt):
    ref = api("git/ref/tags/" + release.tag)["object"]
    require(ref["type"] == "tag", "Lightweight tags cannot publish")
    tag = api("git/tags/" + ref["sha"])
    require(tag["tag"] == release.tag and tag["verification"]["verified"] and
            tag["object"]["type"] == "commit" and tag["object"]["sha"] == sha and
            tag["message"].splitlines()[:3] == [f"Waimanu {release.tag}", "",
                                               f"Artifacts-SHA256: {receipt}"],
            "Invalid tag signature, revision or artifact pin")


def inspect_package(folder, release, sha):
    version = release.version
    files = folder / "assets"
    expected = {"SHA256SUMS", "GUIDE.md", "compose.yaml", "l400-ptf-server", "l400-ptf-create",
                *[f"linux400-{version}-{suffix}" for suffix in
                  ("full-x86_64.iso", "degraded-x86_64.iso", "notices.zip", "sources.zip")]}
    require(not files.is_symlink() and {p.name for p in files.iterdir()} ==
            expected | {"manifest.json", "site.tar"}, "Unexpected asset inventory")
    hashes = {name: file_hash(files / name) for name in sorted(expected)}
    manifest = json.loads((files / "manifest.json").read_bytes())
    image = manifest["docker"]
    require(manifest["version"] == version and manifest["release_tag"] == release.tag and
            manifest["source_commit"] == sha and manifest["assets_sha256"] == hashes and
            image["repository"] == IMAGE and image["scout"]["age_cves"] == 0 and
            re.fullmatch("sha256:[0-9a-f]{64}", image["digest"]), "Invalid release manifest")
    sums = (files / "SHA256SUMS").read_text().splitlines()
    require(sorted(sums) == sorted(f"{v}  {n}" for n, v in hashes.items() if n != "SHA256SUMS"),
            "Incomplete public checksums")
    for name in ("manifest.json", "site.tar"):
        hashes[name] = file_hash(files / name)
    return dict(tag=release.tag, source=sha, assets=hashes, docker=image["digest"],
                archive=file_hash(folder / "image.tar"), website=file_hash(folder / "library.tar"))


def encode(receipt):
    return json.dumps(receipt, sort_keys=True, separators=(",", ":")).encode("ascii")


def upload(release, receipt, folder):
    tag = release.tag
    items = receipt["assets"]
    title = "Waimanu Linux® distribution " + release.version
    label = {"alfa": "Experimental alpha", "beta": "Beta", "ga": "General availability"}[release.channel]
    notes = (f"{label} for x86_64. Verify the ISO images and tools with SHA256SUMS. "
             f"See GUIDE.md for installation and SSH access.\n\n"
             f"[Technical library](https://waimanu.maese.com.ar/versions/{release.canonical}/)\n\n"
             f"Docker Hub image \u0060{IMAGE}:{release.version}\u0060\n\n"
             f"Image digest \u0060{receipt['docker']}\u0060\n\n"
             f"SHA256SUMS digest \u0060{items['SHA256SUMS']}\u0060\n\n"
             f"Source \u0060{receipt['source']}\u0060\n\n"
             f"Help equip the [SLS and DAX research lab](https://github.com/{REPO}/blob/main/SPONSORSHIP.md) "
             "through [GitHub Sponsors](https://github.com/sponsors/andrescastiglia) or "
             "[Patreon](https://patreon.maese.com.ar).\n\n"
             "Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.")
    args = ["--prerelease"] if release.channel != "ga" else []
    releases = json.loads(gh("api", f"repos/{REPO}/releases?per_page=100", "--paginate",
                             "--jq", ".[]|select(.tag_name==\"" + tag + "\")") or "null")
    if not releases:
        gh("release", "create", tag, "-R", REPO, "--verify-tag", "--draft", "--title", title,
           "--notes", notes, *args)
        releases = next(r for r in api("releases?per_page=100") if r["tag_name"] == tag)
    rid = releases["id"]
    require(releases["prerelease"] == (release.channel != "ga") and releases["body"].replace("\r\n", "\n").rstrip() == notes,
            "Unexpected existing release")
    current = {a["name"]: a for a in releases["assets"]}
    require(current.keys() <= items.keys(), "Unrecognized draft asset")
    for name in items:
        if name not in current:
            require(releases["draft"], "Incomplete public release")
            gh("release", "upload", tag, "-R", REPO, str(folder / "assets" / name))
    data = api("releases/" + str(rid))
    check = {a["name"]: a["digest"] for a in data["assets"] if a["state"] == "uploaded"}
    require(check == {n: "sha256:" + h for n, h in items.items()}, "GitHub asset digest mismatch")
    return rid, data["draft"]


def publish(release, sha, folder):
    receipt = inspect_package(folder, release, sha)
    signed_tag(release, sha, hashlib.sha256(encode(receipt)).hexdigest())
    existing = [r for r in tags() if r.tag != release.tag]
    retention(release, existing)
    require(os.environ.get("DOCKERHUB_USERNAME") == "acastiglia" and os.environ.get("DOCKERHUB_TOKEN"),
            "Docker Hub credentials unavailable")
    rid, draft = upload(release, receipt, folder)

    def push(alias):
        subprocess.run([sys.executable, "-IB", str(SOURCE / "scripts/ci/docker_release.py"),
                        "push", str(folder / "image.tar"), release.version, sha, receipt["docker"], alias],
                       check=True, timeout=3600, env={k: os.environ[k] for k in
                       ("HOME", "PATH", "DOCKERHUB_USERNAME", "DOCKERHUB_TOKEN")})

    push(release.version)
    verify_merge(release.branch, sha)
    if draft:
        api("releases/" + str(rid), "--method", "PATCH", "-F", "draft=false", "-f",
            "make_latest=" + ("legacy" if release.channel == "ga" else "false"))
    require(not api("releases/" + str(rid))["draft"], "Release not public")
    for alias in ALIASES[release.channel]:
        push(alias)
    return receipt


def main(mode):
    env = os.environ
    event = json.loads(Path(env["GITHUB_EVENT_PATH"]).read_bytes())
    sha, ref = env["GITHUB_SHA"], env["GITHUB_REF"]
    require(mode in ("candidate", "release") and env["GITHUB_JOB"] == mode and
            env["GITHUB_REPOSITORY"] == REPO and event["repository"]["id"] == REPO_ID and
            env["GITHUB_WORKFLOW_REF"] == f"{REPO}/{FLOW}@{ref}" and env["GITHUB_WORKFLOW_SHA"] == sha and
            env["GITHUB_EVENT_NAME"] == "push" and event["ref"] == ref and
            event["sender"]["id"] == OWNER_ID and env["GITHUB_TRIGGERING_ACTOR"] == OWNER and
            not event["forced"] and not event["deleted"] and env["GITHUB_REF_PROTECTED"].lower() == "true" and
            Path("/opt/waimanu-job/revision").read_text().strip() == sha, "Untrusted event or runner input")
    if mode == "candidate":
        branch = ref.removeprefix("refs/heads/")
        require(ref == "refs/heads/" + branch and not event["created"] and event["after"] == sha,
                "Only branch updates may request tags")
        verify_merge(branch, sha)
        release = next_release(branch, *versions(SOURCE), tags())
        result = dict(tag=release.tag, source=sha, branch=branch)
    else:
        release = parse_tag(ref.removeprefix("refs/tags/"))
        require(event["created"] and ref == "refs/tags/" + release.tag and
                release.version.split("-")[0] == versions(SOURCE)[0], "Invalid release event")
        verify_merge(release.branch, sha)
        result = publish(release, sha, INPUT)
    Path.home().joinpath("result.json").write_bytes(encode(result))
    print(f"Verified {mode} {release.tag} at {sha}")


if __name__ == "__main__":
    main(sys.argv[1])
