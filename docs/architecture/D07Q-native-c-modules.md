# D07Q — Native C relocatable modules and static input snapshots

Original scope F07 R08/R09, not v2. Base40d41b7555ec63119a56b2e46ee6edf9dcd0b2d0. This increment implements the native producer and standalone static binding; authenticated CRTCMOD/catalog module binding remain the next original work, not acceptance.

`c400c --module --input source.c --output NEW` compiles a native64 little-endian ELF ET_REL with -c/-fPIC, no libl400 link, publishes private/no-clobber and catalogs *MODULE/C with manifest and non-executable owner read/write mode. Artifact-only exact1 omits catalog metadata. `--module` conflicts with `--link`. No host/security/profile change.

`c400c --link MODULE` repeated1..8 supplies explicit native relocatables to an ordinary C main program. Inputs must be regular single-link non-setid files, opened no-follow/nonblocking; max16MiB each, aggregate64MiB, stable read and native ELF ET_REL header. Snapshot bytes copied to private staging before the compiler; the linker only sees these copies. Duplicate input paths reject. Direct links accept plain untyped artifacts: this is not catalog authority and does not authorize a service bind. Records ordered SHA256/size with binding_version1/static in direct program manifest, no file payload or private staging paths; artifact-only passes raw ELF as before. No runtime dynamic adoption or module reload. Existing PGMs continue after original input changes; rebuild required.

New *MODULE appended to shared exact object-type allowlist without reordering old IDs; common policy contract v2.6 reflects that addition. The existing BPF execute check still requires exact *PGM, so modules are not callable. Userspace default attribute C; no claims of actual kernel/ARM64 enforcement or installed validation. Current command metadata75 unchanged until service support. New loader binaries expect v2.6; old status cannot certify a matching policy.

Compiler/service consumers use a shared bounded native64 little-endian header check: ELF magic/class/data/version, e_type, host e_machine, header version/size; this is sanity, not complete ELF/ABI/signature verification. Actual compiler/linker checks the remainder. Root0/kernel full/unmapped UID/LLVM/Oracle/ISO/reboot/power-loss remain not executed. No install/container/infra/host/key/credential/network/GitHub/quotas/upload/main/tag/release. Cached dependencies/lock stay unchanged.

Acceptance before checkpoint: real C function module(s)+main link/execution, missing/duplicate symbols/link failure without publication or old-output loss, module non-exec type/mode/manifest and CALL rejection, ELF wrong-kind/host/truncation and path/size/count caps before compiler, deterministic actual-linker wrapper after original module mutation showing snapshot+manifest fingerprints, aliases/failures no output/staging leaks. Shared predicate units only when meaningful; format/build/Clippy/all Rust/Python/native terminal, reviewed local RC and cached C/COBOL helper, support reader regression for v2.6. Synthetic malformed producers separately labelled. Preserve sources/bd45189/all59 archives55 checkpoints and reserve256MiB, independently restore fullbase+cumulative delta. No complete F07/F05/ISO claim.

## Local evidence

PASS1114 distinct Rust/90Python, native29/C publication regression18/support33
and smoke/RC/cached C-GnuCOBOL5/terminal80x24. Initial native3PASS/1FAIL exposed
manifest append-before-create and stopped publication; fixed order, producer
fmt/build/Clippy and native-v3 all pass. First RC failed on changed legacy PGM
stdout; restored exact compatibility phrase, final RC-v2 and C-regression-v2 pass. Shared-library core code unchanged after
its1114 pass, no duplicate suite. Actual linker snapshot race and module deletion
confirm static bytes; malformed header/producer cases synthetic and labelled.
No current CLI service module compilation/binding, real kernel/ARM64/ISO/full,
current PostgreSQL or official remote version/quota acceptance. No dependency
or lock update. See evidence/c-native-modules-20261019 and next catalog increment.
