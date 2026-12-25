# Private boot_id bind: proposed strict reader, not host qualification

2026-10-12. Host proposal is authentic readonly bind at
/run/oracle-ci-linux400/boot_id while retaining ProcSubset=pid. Probe approval is
pending; no mount, security setting or publication applied by this code task.

One crate-private helper is used by ProcessIdentity, ProcessSample and loader
process-instance identity. Normal Linux /proc/sys/kernel/random/boot_id remains
preferred; only ENOENT admits the fixed alternative. Permission/malformed/native
filesystem failures do not trigger another route. No variable path, environment
approval, generated UUID, cache, copied file or fabricated identity.

Native read opens the fixed leaf O_NOFOLLOW and verifies procfs before bounded
UUID parsing. Alternative opens every ancestor by anchored openat with
O_DIRECTORY/O_NOFOLLOW, rejecting CI-owned or group/world-writable ancestors.
This also conservatively rejects ACL write masks; actual coordinator ownership
and namespace isolation remain host responsibilities. The file must be regular,
procfs and readonly according to fstatvfs of the actual open descriptor.

Mount ID is read from that held FD's kernel fdinfo and matched against the
child's own kernel mountinfo. Both evidence files must themselves be procfs.
Exactly one matching mount record must identify root /sys/kernel/random/boot_id,
destination /run/oracle-ci-linux400/boot_id, filesystem proc and per-mount ro
without rw. A proc superblock may be rw while the bind itself is ro. Copies and
other proc UUID sources fail regardless of valid-looking content. Evidence/data
reads are bounded and the FD remains held through validation/read.

Additional host prerequisites to validate before using this code:

- Native path is actually ENOENT in the child, as previously reported.
- /proc/self/fdinfo/FD and /proc/self/mountinfo remain readable proc files under
  ProcSubset=pid; no global /proc exposure is needed. Matching mount ID, origin
  and destination must be visible inside that same child, not only the host.
- Actual bind fstatvfs includes ST_RDONLY; exact mountinfo record is as above.
- CI UID is non-root and cannot write/own ancestors or replace mount evidence.
  Coordinator-created directories must be trusted and locked in the child.
  Namespace-remapped proc owners may appear UID65534, so file UID0 is not used
  as authenticity proof. Do not expand permissions to pass a failed check.
- Supervisor keeps existing namespace/mount restrictions and resource limits;
  untrusted code must not acquire mount-control privileges. Kernel FD evidence
  does not attest an adversarial privileged supervisor or a compromised kernel.
- Authentic UUID matches the coordinator's source for the current kernel boot,
  stays stable across own workers and remains readonly. No UUID is stored in logs.

These requirements are additional readiness evidence, not authorization to mount
or a claim that the proposed host configuration already meets them. If mount IDs
or readonly flags differ, return the actual evidence and revise the design before
qualification; no unchecked fallback is allowed.

Focused tests cover actual native proc read, copied regular files with0444/0666,
actual leaf symlink rejection, invalid UUID payload, missing/duplicate/wrong-source/
wrong-destination/mutable/wrong-fstype mount records, and valid readonly bind
record with rw superblock. The positive alternate record is parser validation,
not execution against a real private bind. Existing consumer identity/PID-reuse
checks are rerun from the new test harness. No whole-suite/kernel/full acceptance
or ARM execution is inferred. Host probe and full native gates remain pending.

Recovery update2026-10-12: parent reports transient Oracle mount/proc/FD probe
passed and fully reverted, without persistent policy or CI activation. The cloud
workspace and validated helper were recovered and committed locally; no private
bind was mounted here and the helper alternate route still requires actual host
execution. This supersedes the earlier probe-pending status, not remaining gates.
