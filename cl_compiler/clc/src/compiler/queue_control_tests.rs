//! Actual generated CL/C, synthetic in-process keyword transport; no runtime.
use super::pending_priority_tests::run;

#[test]
fn reviewed_queue_controls_transport_exact_identity_and_maximum() {
    let (success, output) = run(
        "PGM\nDCL VAR(&MAXIMUM) TYPE(*CHAR) LEN(10) VALUE('4294967295')\nHLDJOBQ JOBQ(QBATCH) OBJID('q-id')\nCHGJOBQ JOBQ(QBATCH) MAXACT(&MAXIMUM) OBJID('q-id')\nRLSJOBQ JOBQ(QBATCH) OBJID('q-id')\nENDPGM",
        true,
        false,
    );
    assert!(success, "{output}");
    assert!(
        output.contains("COMMAND:HLDJOBQ:2\nJOBQ=QBATCH\nOBJID=q-id\n"),
        "{output}"
    );
    assert!(output.contains("COMMAND:CHGJOBQ:3\nJOBQ=QBATCH\nMAXACT=4294967295\nOBJID=q-id\n"));
    assert!(output.ends_with("COMMAND:RLSJOBQ:2\nJOBQ=QBATCH\nOBJID=q-id\n"));
}

#[test]
fn legacy_queue_keywords_remain_valid_and_unconfigured_runtime_never_controls_jobs() {
    let source = "PGM\nHLDJOBQ JOBQ(QBATCH)\nENDPGM";
    let (success, output) = run(source, true, false);
    assert!(success, "{output}");
    assert!(output.ends_with("COMMAND:HLDJOBQ:1\nJOBQ=QBATCH\n"));
    let (success, output) = run(source, false, false);
    assert!(!success);
    assert!(output.contains("RETURN:CPF9898"));
    assert!(!output.contains("COMMAND:"));
}
