"""Operator-side coordinator for one authorized Oracle runner and a signed release handoff."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import tempfile
import time

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from channels import CHANNEL, OWNER_ID, REPO, REPO_ID, parse_tag
from channel_job import FLOW, SOURCE, encode, file_hash, inspect_package, require


def command(*args, data=None):
    return subprocess.check_output(args, input=data, timeout=8500)


def api(path, payload=None):
    argv = ["gh", "api", "repos/" + REPO + "/" + path]
    if payload:
        argv += ["--method", "POST", "--input", "-"]
    return json.loads(command(*argv, data=encode(payload) if payload else None))


def git(repo, *args):
    return command("git", "-C", repo, "--no-replace-objects", *args).decode().strip()


def approved_run(run, source, ref):
    return (run["event"] == "push" and run["path"] == FLOW and run["head_sha"] == source
            and run["repository"]["id"] == run["head_repository"]["id"] == REPO_ID
            and run["actor"]["id"] == run["triggering_actor"]["id"] == OWNER_ID
            and run["head_branch"] == ref)


def pending(source, ref):
    rows = api(f"actions/runs?event=push&head_sha={source}&per_page=100")["workflow_runs"]
    jobs = [run for run in rows if approved_run(run, source, ref) and run["status"] in ("queued", "in_progress")]
    require(len(jobs) <= 1, "Concurrent release runs")
    if not jobs:
        return None
    run, = jobs
    identity = f"{int(run['id'])}-{int(run['run_attempt'])}"
    labels = {"self-hosted", "linux", "arm64", "waimanu-release", "run-" + identity}
    items = api(f"actions/runs/{run['id']}/attempts/{run['run_attempt']}/jobs")["jobs"]
    active = [job for job in items if job["status"] == "queued"]
    if not active:
        return None
    require(len(active) == 1 and set(i.lower() for i in active[0]["labels"]) == labels and
            active[0]["name"] == ("Prepare release tag" if ref in CHANNEL else "Publish validated tag"),
            "Unexpected runner assignment")
    return identity


def source_checks(repo, source):
    require(re.fullmatch("[a-f0-9]{40}", source), "Invalid commit")
    require(git(repo, "rev-parse", source + "^{commit}") == source, "Unresolved commit")
    require(git(repo, "show", source + ":" + FLOW) == (SOURCE / FLOW).read_text().strip(),
            "Review workflow updates before changing the approved coordinator")
    for name in ("channel_job.py", "channels.py", "docker_release.py", "oracle_release_job.sh"):
        require(git(repo, "show", source + ":scripts/ci/" + name) == (HERE / name).read_text().strip(),
                "Review changed release code before assigning a runner")


def reserve(host, identity, directory, package):
    """No registration credential is persisted on the release workstation."""
    ssh = ["ssh", "-o", "BatchMode=yes", "-o", "ServerAliveInterval=20", host]
    tmp = command(*ssh, 'umask 077; test "$(stat -c %u:%a /var/lib/waimanu-channel-staging/incoming)" '
                  '= "$(id -u):700" && mktemp -d /var/lib/waimanu-channel-staging/incoming/waimanu-upload.XXXXXXXXXX').decode().strip()
    require(re.fullmatch(r"/var/lib/waimanu-channel-staging/incoming/waimanu-upload\.[A-Za-z0-9]{10}", tmp), "Unexpected staging path")
    remote = tmp.replace("/incoming/waimanu-upload.", "/jobs/waimanu-channel.")
    unit = "waimanu-channel-" + identity
    with tempfile.TemporaryDirectory() as work:
        tar = Path(work) / "input.tar"
        with tarfile.open(tar, "w") as archive:
            for name in ("source", "revision"):
                archive.add(directory / name, name)
            if package:
                archive.add(package, "package")
            require(all(i.isfile() or i.isdir() for i in archive.getmembers()), "No links in handoff")
        with tar.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        command("scp", "-q", "-o", "BatchMode=yes", "-o", "ServerAliveInterval=20",
                tar, HERE / "oracle_release_job.sh", host + ":" + tmp + "/")
    pin = file_hash(HERE / "oracle_release_job.sh")
    # Both immutable files are checked after copying out of the SSH user's directory.
    init = f"""set -eu
sudo -n mkdir -m700 {remote}
sudo -n install -m400 {tmp}/input.tar {remote}/input.tar
sudo -n install -m500 {tmp}/oracle_release_job.sh {remote}/start
echo '{digest}  {remote}/input.tar' |sudo -n sha256sum --quiet -c -
echo '{pin}  {remote}/start' |sudo -n sha256sum --quiet -c -
sudo -n mkdir {remote}/job
sudo -n tar --no-same-owner -xf {remote}/input.tar -C {remote}/job
sudo -n rm {remote}/input.tar
rm {tmp}/input.tar {tmp}/oracle_release_job.sh
rmdir {tmp}"""
    command(*ssh, init)
    runner = api("actions/runners/generate-jitconfig", dict(
        name=unit, runner_group_id=1, labels=["self-hosted", "Linux", "ARM64", "waimanu-release",
                                              "run-" + identity], work_folder="_work"))
    require(runner["runner"]["name"] == unit, "Unexpected JIT runner")
    # Feed the one-use grant through SSH stdin, never a command argument.
    raw = command(*ssh, f"sudo -n {remote}/start {identity} {remote}",
                  data=runner["encoded_jit_config"].encode("ascii"))
    result = json.loads(raw)
    command(*ssh, f"sudo -n rm -rf -- {remote} /var/lib/private/{unit}; "
            f"if test -L /var/lib/{unit}; then sudo -n unlink /var/lib/{unit}; fi")
    return result


def serve(options):
    repo, ref, sha = options.repo, options.ref, options.sha
    source_checks(repo, sha)
    release = parse_tag(ref) if ref not in CHANNEL else None
    require(bool(release) == bool(options.package), "Only tags consume release packages")
    for _ in range(40):
        identity = pending(sha, ref)
        if identity:
            break
        time.sleep(10)
    require(identity, "No eligible queued job for " + ref)
    with tempfile.TemporaryDirectory() as tmp:
        handoff = Path(tmp)
        (handoff / "revision").write_text(sha + "\n")
        (handoff / "source").mkdir()
        with tarfile.open(fileobj=io.BytesIO(
                command("git", "-C", repo, "--no-replace-objects", "archive", sha))) as archive:
            archive.extractall(handoff / "source", filter="data")
        print("Starting Oracle job", identity, ref, sha, flush=True)
        result = reserve(options.oracle, identity, handoff, options.package)
    require(result["source"] == sha, "Runner returned wrong source")
    version = parse_tag(result["tag"])
    if release:
        require(version == release and result == inspect_package(options.package, release, sha),
                "Runner receipt differs from local package")
    else:
        require(result["branch"] == version.branch == ref, "Channel mismatch")
    run_id, attempt = identity.split("-")
    for _ in range(45):
        run = api(f"actions/runs/{run_id}/attempts/{attempt}")
        if run["status"] == "completed":
            break
        time.sleep(4)
    require(approved_run(run, sha, ref) and run["conclusion"] == "success", "Job did not succeed")
    with options.output.open("xb") as out:
        out.write(encode(dict(result=result, run=identity)))
    print("Oracle verified", identity, result["tag"], sha)


def sign(options):
    result = json.loads(options.candidate.read_bytes())
    sha = result["result"]["source"]
    rel = parse_tag(result["result"]["tag"])
    source_checks(options.repo, sha)
    run_id, attempt = result["run"].split("-")
    require(run_id.isdecimal() and attempt.isdecimal(), "Invalid run reference")
    run = api(f"actions/runs/{run_id}/attempts/{attempt}")
    require(approved_run(run, sha, rel.branch) and run["conclusion"] == "success",
            "A completed branch handoff is required")
    require(api("git/ref/heads/" + rel.branch)["object"]["sha"] == sha, "Source moved")
    receipt = inspect_package(options.package, rel, sha)
    pin = hashlib.sha256(encode(receipt)).hexdigest()
    tag = "refs/tags/" + rel.tag
    remote = "git@github.com:" + REPO + ".git"
    require(not git(options.repo, "ls-remote", remote, tag), "Remote tag already exists")
    if not git(options.repo, "tag", "--list", rel.tag):
        git(options.repo, "tag", "-s", rel.tag, sha, "-m", "Waimanu " + rel.tag,
            "-m", "Artifacts-SHA256: " + pin)
    git(options.repo, "verify-tag", tag)
    require(git(options.repo, "rev-parse", tag + "^{commit}") == sha and
            git(options.repo, "for-each-ref", "--format=%(subject)%0a%0a%(contents:body)", tag) ==
            f"Waimanu {rel.tag}\n\nArtifacts-SHA256: {pin}", "Conflicting local release tag")
    git(options.repo, "push", remote, tag + ":" + tag)
    print("Signed tag published", rel.tag, pin)


if __name__ == "__main__":
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, required=True)
    actions = parser.add_subparsers(required=True)
    runner = actions.add_parser("job")
    runner.add_argument("--oracle", required=True)
    runner.add_argument("--ref", required=True)
    runner.add_argument("--sha", required=True)
    runner.add_argument("--output", type=Path, required=True)
    runner.add_argument("--package", type=Path)
    runner.set_defaults(handler=serve)
    signer = actions.add_parser("tag")
    signer.add_argument("--candidate", type=Path, required=True)
    signer.add_argument("--package", type=Path, required=True)
    signer.set_defaults(handler=sign)
    args = parser.parse_args()
    args.handler(args)
