//! Generated Rust is compiled by build.rs. The interpreter and native entry use
//! independent sessions with real typed working records, not scripted I/O replies.
//! No persistent PF/LF, SQL engine, job, terminal or F09 operation is involved.
use l400_format_bindings::{Kind, RecordBinding};
use l400_prtf::{PageSize, ReportPlan, Values};
use l400_rpg_frontend::{
    Diagnostic, ExecutionLimits,
    io::{InputFile, InputSession, IoProgram},
    native::NativeIoProgram,
    sql::HostFrame,
};
use l400_rpg_native_example as compiled;
use std::collections::BTreeMap;

const READ: &str = include_str!("../../examples/record_input.rpgle");
const MUTATE: &str = include_str!("../../examples/record_mutations.rpgle");
const EDGES: &str = include_str!("../fixtures/record_edges.rpgle");
const DDS: &str = include_str!("../../examples/record_input.dds");
type Build = fn(&IoProgram) -> Result<NativeIoProgram, Diagnostic>;
fn layout() -> RecordBinding {
    RecordBinding::compile(Kind::Printer, DDS, "LINE").unwrap()
}
fn row(dept: &str, id: &str, amount: &str) -> Vec<u8> {
    layout()
        .encode(&Values::from([
            ("DEPT".into(), dept.into()),
            ("ID".into(), id.into()),
            ("AMOUNT".into(), amount.into()),
        ]))
        .unwrap()
}
fn data() -> Vec<Vec<u8>> {
    vec![
        row("A", "2", "1.25"),
        row("B", "1", "10.00"),
        row("A", "1", "2.50"),
        row("A", "2", "3.75"),
    ]
}
fn session(p: &IoProgram, rows: &[Vec<u8>]) -> InputSession {
    let binding = p
        .bind_file("Orders", "Row", &layout(), &["DEPT", "ID"])
        .unwrap();
    p.bind_inputs(vec![InputFile::from_records(&binding, rows).unwrap()])
        .unwrap()
}
fn values(p: &IoProgram, f: &HostFrame) -> Vec<(String, String)> {
    p.variables()
        .into_iter()
        .map(|name| {
            let value = f.text(&name).unwrap();
            (name, value)
        })
        .collect()
}
fn same(p: &IoProgram, a: &InputSession, b: &InputSession, fa: &HostFrame, fb: &HostFrame) {
    assert_eq!(values(p, fa), values(p, fb));
    assert_eq!(a.records("Orders").unwrap(), b.records("Orders").unwrap());
    assert_eq!(
        a.file_status("Orders").unwrap(),
        b.file_status("Orders").unwrap()
    );
}
fn report(p: &IoProgram, f: &HostFrame) -> String {
    let binding = RecordBinding::compile(Kind::Printer, DDS, "SUMMARY").unwrap();
    let adapter = p.bind_record("Summary", &binding).unwrap();
    let record = binding.decode(&f.encode_record(&adapter).unwrap()).unwrap();
    let report = l400_prtf::render(
        &l400_prtf::parse(DDS).unwrap(),
        &ReportPlan {
            size: PageSize::new(4, 80).unwrap(),
            header: None,
            detail: "SUMMARY".into(),
            total: None,
            sums: vec![],
        },
        &Values::new(),
        &[record],
    )
    .unwrap();
    assert_eq!(report.pages.len(), 1);
    report
        .pages
        .iter()
        .flat_map(|p| p.lines.iter().cloned())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn compiled_reads_and_mutations_match_all_fields_records_status_and_actual_report() {
    for (source, build, subtotal, grand) in [
        (
            READ,
            compiled::record_input::program as Build,
            "5.00",
            "17.50",
        ),
        (MUTATE, compiled::record_mutations::program, "6.00", "13.00"),
    ] {
        let p = IoProgram::compile(source).unwrap();
        let native = build(&p).unwrap();
        let buffers = data();
        let original = buffers.clone();
        let (mut a, mut b) = (session(&p, &buffers), session(&p, &buffers));
        let mut fa = p.host_frame(&BTreeMap::new()).unwrap();
        let mut fb = native.host_frame(&BTreeMap::new()).unwrap();
        a.execute(&mut fa).unwrap();
        b.execute_native(&native, &mut fb).unwrap();
        same(&p, &a, &b, &fa, &fb);
        assert_eq!(buffers, original); // caller's encoded inputs remain owned copies
        assert_eq!(fb.text("Summary.SUBTOTAL").unwrap(), subtotal);
        assert_eq!(fb.text("Summary.GRAND").unwrap(), grand);
        assert_eq!(fb.text("Summary.ALLROWS").unwrap(), "4");
        assert_eq!(report(&p, &fa), report(&p, &fb));
        assert!(report(&p, &fb).contains(grand));
        for buffer in b.records("Orders").unwrap() {
            layout().decode(&buffer).unwrap();
        }
    }
}

#[test]
fn compiled_io_key_procedure_locals_const_references_and_expression_order_match() {
    let p = IoProgram::compile(EDGES).unwrap();
    let native = compiled::record_edges::program(&p).unwrap();
    for (phase, saved, n, amount) in [(8, "2.50", "1", "1.25"), (9, "0.00", "2", "5.25")] {
        let (mut a, mut b) = (session(&p, &data()), session(&p, &data()));
        let inputs = BTreeMap::from([("Phase".into(), phase.to_string())]);
        let (mut fa, mut fb) = (
            p.host_frame(&inputs).unwrap(),
            native.host_frame(&inputs).unwrap(),
        );
        a.execute(&mut fa).unwrap();
        b.execute_native(&native, &mut fb).unwrap();
        same(&p, &a, &b, &fa, &fb);
        assert_eq!(fb.text("Saved").unwrap(), saved);
        assert_eq!(fb.text("N").unwrap(), n);
        assert_eq!(fb.text("Row.AMOUNT").unwrap(), amount);
        assert!(fb.text("Wanted").is_err());
    }
}

#[test]
fn compiled_errors_preserve_exact_operation_prefix_and_diagnostics() {
    let p = IoProgram::compile(EDGES).unwrap();
    let native = compiled::record_edges::program(&p).unwrap();
    for phase in [1, 2, 3, 5, 10, 12] {
        let (mut a, mut b) = (session(&p, &data()), session(&p, &data()));
        let inputs = BTreeMap::from([("Phase".into(), phase.to_string())]);
        let (mut fa, mut fb) = (
            p.host_frame(&inputs).unwrap(),
            p.host_frame(&inputs).unwrap(),
        );
        let ea = a.execute(&mut fa).unwrap_err();
        let eb = b.execute_native(&native, &mut fb).unwrap_err();
        assert_eq!(ea, eb, "Phase {phase}");
        same(&p, &a, &b, &fa, &fb);
        assert_eq!(
            b.records("Orders").unwrap().len(),
            match phase {
                1 => 3,
                5 => 5,
                _ => 4,
            }
        );
        if phase == 5 {
            assert_eq!(fb.text("N").unwrap(), "32767");
        }
    }
}

#[test]
fn compiled_key_change_duplicate_order_and_group_eof_match() {
    let p = IoProgram::compile(EDGES).unwrap();
    let native = compiled::record_edges::program(&p).unwrap();
    for (phase, saved, ended) in [(4, "3.75", "*OFF"), (7, "1.25", "*ON")] {
        let (mut a, mut b) = (session(&p, &data()), session(&p, &data()));
        let inputs = BTreeMap::from([("Phase".into(), phase.to_string())]);
        let (mut fa, mut fb) = (
            p.host_frame(&inputs).unwrap(),
            p.host_frame(&inputs).unwrap(),
        );
        a.execute(&mut fa).unwrap();
        b.execute_native(&native, &mut fb).unwrap();
        same(&p, &a, &b, &fa, &fb);
        assert_eq!(fb.text("Saved").unwrap(), saved);
        assert_eq!(fb.text("Ended").unwrap(), ended);
    }
}

#[test]
fn compiled_session_keeps_position_across_calls_and_only_caller_rewinds() {
    let p = IoProgram::compile(EDGES).unwrap();
    let native = compiled::record_edges::program(&p).unwrap();
    let (mut a, mut b) = (session(&p, &data()), session(&p, &data()));
    for iteration in 0..7 {
        if iteration == 6 {
            a.rewind("Orders").unwrap();
            b.rewind("Orders").unwrap();
        }
        let inputs = BTreeMap::from([("Phase".into(), "6".into())]);
        let (mut fa, mut fb) = (
            p.host_frame(&inputs).unwrap(),
            p.host_frame(&inputs).unwrap(),
        );
        let ra = a.execute(&mut fa);
        let rb = b.execute_native(&native, &mut fb);
        assert_eq!(ra, rb);
        same(&p, &a, &b, &fa, &fb);
        if iteration == 5 {
            assert!(rb.is_err());
        }
        if iteration == 6 {
            assert_eq!(fb.text("Row.ID").unwrap(), "1");
        }
    }
    let mut empty = session(&p, &[]);
    let mut f = p
        .host_frame(&BTreeMap::from([("Phase".into(), "6".into())]))
        .unwrap();
    empty.execute_native(&native, &mut f).unwrap();
    assert_eq!(f.text("Ended").unwrap(), "*ON");
}

#[test]
fn compiled_capacity_rejection_keeps_buffers_and_all_record_state() {
    let p = IoProgram::compile(EDGES).unwrap();
    let native = compiled::record_edges::program(&p).unwrap();
    let rows = vec![row("A", "1", "2.50"); 4096];
    let (mut a, mut b) = (session(&p, &rows), session(&p, &rows));
    let inputs = BTreeMap::from([("Phase".into(), "11".into())]);
    let (mut fa, mut fb) = (
        p.host_frame(&inputs).unwrap(),
        p.host_frame(&inputs).unwrap(),
    );
    let before = a.records("Orders").unwrap();
    let ea = a.execute(&mut fa).unwrap_err();
    let eb = b.execute_native(&native, &mut fb).unwrap_err();
    assert_eq!(ea, eb);
    assert!(eb.message.contains("4096"));
    same(&p, &a, &b, &fa, &fb);
    assert_eq!(b.records("Orders").unwrap(), before);
    // Eligibility/bookmark also unchanged: both can still read the first record.
    let inputs = BTreeMap::from([("Phase".into(), "6".into())]);
    let (mut fa, mut fb) = (
        p.host_frame(&inputs).unwrap(),
        p.host_frame(&inputs).unwrap(),
    );
    a.execute(&mut fa).unwrap();
    b.execute_native(&native, &mut fb).unwrap();
    same(&p, &a, &b, &fa, &fb);
    assert_eq!(fb.text("Row.ID").unwrap(), "1");
}

#[test]
fn compiled_budgets_match_interpreter_sites_and_entire_effect_prefix() {
    for (source, build) in [
        (READ, compiled::record_input::program as Build),
        (MUTATE, compiled::record_mutations::program),
        (EDGES, compiled::record_edges::program),
    ] {
        let p = IoProgram::compile(source).unwrap();
        let native = build(&p).unwrap();
        for steps in [1, 2, 3, 5, 8, 12, 24, 48, 80, 128, 1000] {
            for call_depth in [1, 2, 32] {
                let limits = ExecutionLimits { steps, call_depth };
                let (mut a, mut b) = (session(&p, &data()), session(&p, &data()));
                let inputs = if source == EDGES {
                    BTreeMap::from([("Phase".into(), "8".into())])
                } else {
                    BTreeMap::new()
                };
                let (mut fa, mut fb) = (
                    p.host_frame(&inputs).unwrap(),
                    p.host_frame(&inputs).unwrap(),
                );
                assert_eq!(
                    a.execute_with_limits(&mut fa, limits),
                    b.execute_native_with_limits(&native, &mut fb, limits),
                    "{limits:?}"
                );
                same(&p, &a, &b, &fa, &fb);
            }
        }
    }
}

#[test]
fn compiled_entry_requires_exact_typed_program_and_valid_frame_before_any_effect() {
    let p = IoProgram::compile(MUTATE).unwrap();
    let native = compiled::record_mutations::program(&p).unwrap();
    let other = IoProgram::compile(&MUTATE.replace("Add(1.00)", "Add(2.00)")).unwrap();
    assert!(compiled::record_mutations::program(&other).is_err());
    assert!(native.validate_program(&other).is_err());
    let mut s = session(&other, &data());
    let before = s.records("Orders").unwrap();
    let mut f = other.host_frame(&BTreeMap::new()).unwrap();
    let values_before = values(&other, &f);
    assert!(
        s.execute_native(&native, &mut f)
            .unwrap_err()
            .message
            .contains("differ")
    );
    assert_eq!(values(&other, &f), values_before);
    assert_eq!(s.records("Orders").unwrap(), before);
    let mut s = session(&p, &data());
    let mut wrong_frame = IoProgram::compile(EDGES)
        .unwrap()
        .host_frame(&BTreeMap::new())
        .unwrap();
    assert!(s.execute_native(&native, &mut wrong_frame).is_err());
    assert_eq!(s.records("Orders").unwrap(), before);
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let values_before = values(&p, &f);
    assert!(
        s.execute_native_with_limits(
            &native,
            &mut f,
            ExecutionLimits {
                steps: 0,
                call_depth: 1
            }
        )
        .is_err()
    );
    assert_eq!(values(&p, &f), values_before);
    assert_eq!(s.records("Orders").unwrap(), before);
}

#[test]
fn compiled_unkeyed_copy_to_keyed_file_keeps_independent_cursors_and_states() {
    let p = IoProgram::compile(include_str!("../fixtures/record_files.rpgle")).unwrap();
    let native = compiled::record_files::program(&p).unwrap();
    let make = || {
        let files = [
            ("Source", &[][..], data()),
            ("Target", &["DEPT", "ID"][..], vec![]),
        ]
        .into_iter()
        .map(|(name, keys, rows)| {
            let binding = p.bind_file(name, "Row", &layout(), keys).unwrap();
            InputFile::from_records(&binding, &rows).unwrap()
        })
        .collect();
        p.bind_inputs(files).unwrap()
    };
    let (mut a, mut b) = (make(), make());
    let (mut fa, mut fb) = (
        p.host_frame(&BTreeMap::new()).unwrap(),
        native.host_frame(&BTreeMap::new()).unwrap(),
    );
    a.execute(&mut fa).unwrap();
    b.execute_native(&native, &mut fb).unwrap();
    assert_eq!(values(&p, &fa), values(&p, &fb));
    for file in ["Source", "Target"] {
        assert_eq!(a.records(file).unwrap(), b.records(file).unwrap());
        assert_eq!(a.file_status(file).unwrap(), b.file_status(file).unwrap());
    }
    assert_eq!(fb.text("Total").unwrap(), "17.50");
    assert_eq!(fb.text("SourceEnd").unwrap(), "*ON");
    assert_eq!(fb.text("TargetEnd").unwrap(), "*OFF");
    assert_eq!(b.records("Source").unwrap(), data());
    assert_eq!(b.records("Target").unwrap().len(), 3);
}
