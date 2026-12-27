"""Run a signed release transaction on the authorized x86_64 build station."""
from pathlib import Path
import argparse
import fcntl
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from channels import CHANNEL, REPO, parse_tag
from channel_job import FLOW, encode, file_hash, inspect_package, require
from serve_channel import api, approved_run, git, serve, sign, source_checks


def run(*args, env=None):
    subprocess.run(args, check=True, env=env)


def prepare(build, work, site, rel, sha, store):
    package = work / "package"
    def verify(candidate):
        receipt = inspect_package(candidate, rel, sha)
        require(receipt["assets"]["site.tar"] == file_hash(site), "Packaged site differs from qualification")

    if package.exists():
        verify(package)
        return package
    source = build / "source"
    require(git(source, "rev-parse", "HEAD") == sha and not git(source, "status", "--porcelain"),
            "Use the original clean build checkout")
    env = dict(os.environ, WAIMANU_RELEASE_TAG=rel.tag)
    cli = [sys.executable, "-IB"]
    with tempfile.TemporaryDirectory(dir=work) as temp:
        directory = Path(temp)
        out = directory / "stage"
        data = directory / "package"
        data.mkdir()
        assets = data / "assets"
        archive = build / "container" / f"linux400-{rel.version}-ssh-amd64.docker.tar.gz"
        digest = subprocess.check_output([*cli, HERE / "docker_release.py", "prepare", archive,
                                          rel.version, sha, data / "image.tar"], text=True).strip()
        run(*cli, source / "scripts/build/public_alpha.py", "--output", out,
            "--source-commit", sha, "--release-tag", rel.tag, "--docker-digest", digest,
            "--preview", build / "private-preview", "--tools", build / "station",
            "--notices", build / "notices", env=env)
        (out / "assets").rename(assets)
        shutil.copyfile(out / "repository/manifest.json", assets / "manifest.json")
        shutil.copyfile(site, assets / "site.tar")
        run(*cli, HERE / "site_release.py", "--store", store, "--tag", rel.tag,
            "--single", site, "--sha256", file_hash(site), "--output", data / "library.tar", env=env)
        verify(data)
        data.rename(package)
    return package


def deploy(host, sha, package, store, rel):
    archive = package / "library.tar"
    digest = file_hash(archive)
    previous = subprocess.check_output(["ssh", host, "sudo -n readlink /srv/waimanu/current"],
                                       text=True).strip()
    require(re.fullmatch(r"releases/[a-zA-Z0-9.-]+", previous), "Invalid previous release")
    if previous != f"releases/reviewed-{sha}-{digest}":
        program = (f"set -o pipefail; cat | sudo -n -u waimanu-web python3 -IB /opt/waimanu/publish.py "
                   f"--install-reviewed {sha} {digest} {previous}")
        with archive.open("rb") as stream:
            subprocess.run(["ssh", host, program], check=True, stdin=stream, timeout=240)
    remote = subprocess.check_output(["curl", "--proto", "=https", "--retry", "3", "--max-time", "45",
                                      "--fail", "--silent", "--show-error",
                                      "https://waimanu.maese.com.ar/versions.json?release=" + digest])
    require(any(v["tag"] == rel.canonical and v["sha256"] == file_hash(package / "assets/site.tar")
                for v in json.loads(remote)["versions"]), "New edition unavailable at the public origin")
    run(sys.executable, "-IB", HERE / "site_release.py", "--store", store, "--commit", rel.tag,
        "--sha256", digest)


def pipeline(opt, branch, sha):
    source_checks(opt.repo, sha)
    work = opt.state / sha
    work.mkdir(exist_ok=True)
    candidate = work / "candidate.json"
    store = opt.state / "library"
    build = work / "build"
    require(git(opt.repo, "rev-parse", f"origin/{branch}") == sha, "Refresh local branch first")
    if not candidate.exists():
        serve(argparse.Namespace(repo=opt.repo, ref=branch, sha=sha, oracle=opt.oracle,
                                 package=None, output=candidate))
    intent = json.loads(candidate.read_bytes())["result"]
    rel = parse_tag(intent["tag"])
    require(rel.branch == branch and intent["source"] == sha, "Unexpected tag request")
    args = [rel.tag, sha, build, branch]
    site = work / "site.tar"
    if not (work / "qualified").exists():
        # The private station owns hardware paths and offline toolchain pins.
        run(opt.station / "qualify", rel.tag, sha, site, branch)
        if not (work / "built").exists():
            run(opt.station / ("resume" if build.exists() else "build"), *args)
            (work / "built").write_text(sha)
        require((build / "progress").read_text().splitlines()[-1].endswith(f"READY {rel.tag} {sha}"),
                "The station must pass every qualification gate")
        (work / "qualified").write_text(file_hash(site))
    require((work / "qualified").read_text() == file_hash(site), "Library changed")
    package = prepare(build, work, site, rel, sha, store)
    receipt = work / "published.json"
    if not receipt.exists():
        tag = "refs/tags/" + rel.tag
        if not git(opt.repo, "ls-remote", "git@github.com:" + REPO + ".git", tag):
            sign(argparse.Namespace(repo=opt.repo, candidate=candidate, package=package))
        serve(argparse.Namespace(repo=opt.repo, ref=rel.tag, sha=sha, oracle=opt.oracle,
                                 package=package, output=receipt))
    require(json.loads(receipt.read_bytes())["result"] == inspect_package(package, rel, sha),
            "Published files differ from signed inputs")
    deploy(opt.oracle, sha, package, store, rel)
    # Verify anonymous downloads before retiring only superseded previews.
    run(sys.executable, "-IB", HERE / "retire_previews.py", "--repo", REPO, "--tag", rel.tag,
        "--sha", sha, "--backup", work / "backup", "--apply")
    (work / "complete").write_text(rel.tag + "\n")


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("repo", "state", "station"):
        parser.add_argument("--" + arg, required=True, type=Path)
    parser.add_argument("--oracle", required=True)
    parser.add_argument("--branch", choices=CHANNEL)
    opt = parser.parse_args()
    require(re.fullmatch("[A-Za-z0-9][A-Za-z0-9_.-]+", opt.oracle), "Invalid host alias")
    opt.state.mkdir(mode=0o700, parents=True, exist_ok=True)
    with (opt.state / "lease").open("a") as lease:
        fcntl.flock(lease, fcntl.LOCK_EX | fcntl.LOCK_NB)
        for branch in ([opt.branch] if opt.branch else CHANNEL):
            run("git", "-C", opt.repo, "fetch", "--quiet", "--no-tags", "origin",
                f"refs/heads/{branch}:refs/remotes/origin/{branch}")
            sha = git(opt.repo, "rev-parse", "origin/" + branch)
            if (opt.state / sha / "complete").exists():
                continue
            if not opt.branch and not (opt.state / sha / "candidate.json").exists():
                runs = api(f"actions/runs?event=push&head_sha={sha}&per_page=100")["workflow_runs"]
                if not any(approved_run(r, sha, branch) and r["status"] in ("queued", "in_progress")
                           for r in runs if r.get("path") == FLOW):
                    continue
            pipeline(opt, branch, sha)


if __name__ == "__main__":
    main()
