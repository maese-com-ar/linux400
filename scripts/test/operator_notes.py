"""Write an operator draft using a small public subset of a checked candidate."""

import re
from pathlib import Path

GUIDE = Path(__file__).resolve().parents[2] / "docs/plan/gates/operator-handover.md"


def token(value, pattern):
    if not re.fullmatch(pattern, value):
        raise ValueError("Unexpected field for operator notes")
    return f"`{value}`"


def draft(review, review_sha256):
    # Do not interpolate free text, logs, participant codes or private paths.
    candidate = review["candidate"]
    version = token(candidate["version"], r"[A-Za-z0-9][A-Za-z0-9._+-]{0,127}")
    commit = token(candidate["source_commit"], r"[a-f0-9]{40}")
    digest = token(f"L400-REVIEW-SHA256 {review_sha256}", r"L400-REVIEW-SHA256 [a-f0-9]{64}")
    missing = ", ".join(token(item, r"(?:full/|degraded/)?[A-Za-z0-9-]{1,64}") for item in review["pending"])
    lines = ["## Verified candidate details", "",
             f"Version {version} from commit {commit}.",
             "Review report SHA-256", "", digest, "",
             "These results cover the lab tests. Acceptance and publication",
             "require separate decisions by the responsible owners.", "",
             "### Outstanding checks", "", missing or "The report lists no outstanding checks.", ""]
    if audit := review.get("dependency_audit"):
        pin = token(audit["sha256"], r"[a-f0-9]{64}")
        checked = token(audit["checked_at"], r"[0-9T:.+-]{19,40}")
        rust = token(audit["rust"], r"[0-9]+\.[0-9]+\.[0-9]+")
        lines.extend(["### Dependency audit", "",
                      f"Versions checked at {checked}. Audit report SHA-256 {pin}.",
                      f"Rust {rust}, {int(audit['direct'])} direct crates and {int(audit['locks'])} lockfiles.",
                      f"The audit checked {int(audit['registry'])} registry versions. "
                      f"Versions requiring adaptation — {len(audit['requires_adaptation'])}.", ""])
    licenses = {}
    for profile in ("full", "degraded"):
        record = review["profiles"][profile]
        pin = token(candidate["media_sha256"][profile], r"[a-f0-9]{64}")
        lines.extend([f"### Profile `{profile}`", "", f"ISO SHA-256 {pin}.", ""])
        if profile == "full":
            lines.append("The checks covered BPF LSM, BTF, cgroups v2 and the ZFS catalog.")
        elif record.get("application_snapshot"):
            lines.append("The application ran in a container and on the installed disk without BPF LSM.")
        else:
            lines.append("The second application test on the installed degraded disk is missing.")
        components = record["components"]
        if components:
            counts = components["counts"]
            lines.append(f"The inventory lists {int(counts['cargo'])} Cargo packages, "
                         f"{int(counts['userspace'])} userspace packages, {int(counts['kernel_inputs'])} kernel inputs "
                         f"and {int(counts['builder'])} build packages.")
            for component in components["licenses_to_review"]:
                key = token(component, r"[a-z_]+/[A-Za-z0-9_+.~-]+@[A-Za-z0-9_+.~-]+")
                licenses.setdefault(key, []).append(profile)
        if upgrade := record.get("upgrade"):
            old = token(upgrade["source_commit"], r"[a-f0-9]{40}")
            source = token(upgrade["iso_sha256"], r"[a-f0-9]{64}")
            lines.extend(["", f"The upgrade test included rollback to commit {old}.",
                          f"Previous ISO SHA-256 {source}."])
        if load := record.get("load"):
            lines.extend(["", f"The test requested {int(record['requested_seconds'])} s of mixed load "
                          f"and recorded {int(load['transactions'])} transactions.",
                          "Local p95 times are in milliseconds.", "",
                          "| Echo 80 | Echo 132 | Navigation 80 | Navigation 132 | Query | Listing |",
                          "| --- | --- | --- | --- | --- | --- |"])
            metrics = ("echo80", "echo132", "navigation80", "navigation132", "indexed", "listing")
            lines.append("| " + " | ".join(f"{load['p95_ms'][k]:.6f}" for k in metrics) + " |")
        if recovery := record.get("disaster"):
            lines.extend(["", "The 10 GiB recovery test measured "
                          f"an RPO of {int(recovery['rpo_us']) / 10**6:.6f} s "
                          f"and an RTO of {int(recovery['rto_ns']) / 10**9:.9f} s."])
        lines.append("")
    if licenses:
        lines.extend(["### License declarations awaiting review", "",
                      "| Component | Profiles |", "| --- | --- |"])
        for name, profiles in sorted(licenses.items()):
            lines.append(f"| {name} | {', '.join(profiles)} |")
        lines.append("")
    guide = GUIDE.read_text(encoding="utf-8")
    mark = "| Release detail | Owner's record |"
    if guide.count(mark) != 1:
        raise ValueError("Missing operator guide table")
    return guide.replace(mark, "\n".join(lines + ["## Release owner decisions", "", mark]))
