# D07R — Authenticated catalog C modules and explicit static program binding

Original F07 R08/R09. Base572c09f84e84a7112ac9d9b6850e64e4500e3e77, policyv2.6, metadata75 before edits. Implement CRTCMOD MODULE(LIB/NAME) SRCFILE(...) SRCMBR(...) using configured existing C frontend --module under existing peer worker/limits; support explicit REPLACE(*YES), TEXT/includes and held OUTPUT listing. Require current compiled command use/fresh NSS, library change/source use, module all on replacement, preserve old identity/owner/grants through existing namespace journal. Only import bounded ET_REL module bytes; metadata belongs to service, never worker xattrs. Mode0600/nonexec, CALL rejects.

CRTPGM retains required C source/main and optional MODULE(LIB/A LIB/B)1..8 explicit catalog dependencies. This is documented source+module Linux/400 subset, not IBM source-less binder. Reject MODULE on CL/COBOL compile; CRTCMOD rejects PGM. Current library/module *USE and exact *MODULE/C, stable regular singlelink/nonsetid/bounded16MiB+64MiB bytes, manifest checksum and current catalog ID captured before compiler. Reject duplicate references/identities, malformed/wildcard/unqualified names. Private copies in worker, c400 snapshots again before linker. Metadata stores binding_version1/static, ordered logical reference/catalog ID/SHA/size alongside declared source/include snapshots; combined input extension<=3072 bytes. No private worker paths/payload in dependency manifest.

Before new module or bound program publication, recheck fresh NSS/compiled command and dependency authorities/ID/content; failure preserves previous target. Existing catalog lock/journal remains publication boundary; no automatic retry or replay. Static PGMs continue after modules are renamed/deleted/replaced/grants revoked, using captured linked bytes, requiring explicit rebuild for changes. This is no runtime adoption, no promise of revoking already copied/linked code. Direct untrusted artifacts are not accepted as catalog dependencies.

Metadata76 includes CRTCMOD and CRTPGM MODULE for CLI/F4/catalog/CL/C shared runtime; no new custom parser or C ABI. Generic module copy may be enabled through existing CPYOBJ only if same manifest/journal/type metadata path supports it, with authority and no setid (no host protection test). New object/type/policy already introduced D07Q, no new policy version/hook/host change. Existing PGM/CL/COBOL source compilations and worker-failure protections must regress. No dependency/lock/network/install/container/infra/security/credentials change.

Acceptance: actual authenticated source->module->bound C PGM/CALL, manifest logical IDs/hashes/ordered binding/F4 metadata, multi-module/header include, failed/successful module and bound-program replacement with prior bytes/ID/grants usable, rebuild updates but previously bound output stable; module CALL/type/manifest/identity/authority failures and malformed inputs before effect, restart and source CL/C callers. Own-UID synthetic authority/catalog mutations are labelled fixtures, never foreignUID/full acceptance. Test revalidation after actual paused compiler against changed ID/hash/authority; preserve target/no replay. Unit selectors/fingerprint contracts when meaningful; full reviewed Rust/Python/build/fmt/Clippy/native terminal/RC/cached C-COBOL, relevant C publication/module regressions, no accepted35s/oldrestore repetition.

CL/COBOL modules, SRVPGM/export signatures/binding directories/reference ABI/activation, application/RPG/adapters/SQL/DSPF/PRTF and complete F05–F13 remain original open work. Header validation is sanity, manifests constructor integrity not trust signatures. PostgreSQL current; Db2 future. Actual kernel/ARM64/root0/full/foreignUID/Oracle/ISO/reboot/powerloss/currentPG/providerquota/upstream not executed; no remote/GitHub/upload/main/tag/release. Preserve all60 prior archives56checkpoints/bd45189/original sources and256MiBreserve; new independently restored cumulative delta requires immutable fullbase.

## Cierre local y continuidad, 2026-10-20

Implemented scope is CRTCMOD plus source-required CRTPGM MODULE, current
metadata76 and native C modules only. CPYOBJ/RNMOBJ/DLTOBJ use existing
authority/journal; fresh source/main+headers and ordered module identities/bytes
are fingerprinted. Destination dev/inode/catalog ID/current authority rechecked.

PASS1116 distinct Rust/90Python/native34 and terminal80x24. Initial owner-only
fixture mistake and actual missing MODULE lifecycle allowlist resolved and
preserved; final core-v2 and native-v3 passed on19/10. Executor subsequently
failed; recovery20/10 verifies saved workspace/binary/log/archive hashes, with
changed hostname and absent prior/tmp restore folders explicitly recorded. No
worker environment replacement/restart or duplicated accepted suites. Pending
raw-module29/C-publication18 and eight metadata-client regressions, RC and
cached C/GnuCOBOL5 completed after access returned. RC's prescribed Cargo gate
is not additional distinct Rust coverage. Helper cache is not installed Alpine.

No full ILE/native kernel/ARM64/root0/foreignUID/ISO/current PostgreSQL/Oracle
qualification. Source-less binder, other-language modules, exports/signatures/
SRVPGM/byref/activation and complete original phases remain open. This changes
no dependency/lock version or host/security/credential/infrastructure/network.
See evidence/catalog-c-modules-20261019/VALIDATION.json and recovery proof.

[D07T](D07T-catalog-cl-modules.md) subsequently adds authenticated CL modules
and mixed static binding, keeping the C manifest shape and publication contract.
Original D07R evidence above remains the dated C-only checkpoint.
