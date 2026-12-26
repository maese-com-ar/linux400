use super::*;
use crate::{auth::L400Authority, service::activation::tests::Fixture};
unsafe extern "C" {
    fn cob_is_initialized() -> i32;
    fn cob_init(argc: i32, argv: *mut *mut std::ffi::c_char);
    fn cob_tidy() -> i32;
    fn cob_post_v1(state: *mut c_void, call: *const c::Call) -> u32;
    fn cob_read_v1(state: *mut c_void, call: *const c::Call) -> u32;
    fn COBE2CLIENT(post: *const *const Host, read: *const *const Host) -> i32;
}
thread_local! {static REVOKE:std::cell::RefCell<Option<(std::path::PathBuf,String)>>=const{std::cell::RefCell::new(None)};}
#[unsafe(no_mangle)]
pub extern "C" fn fixture_service_cobol_revoke() -> i32 {
    REVOKE.with_borrow(|value| {
        let Some((path, profile)) = value else {
            return 8;
        };
        crate::auth::set_object_authorities(
            path,
            &[
                (profile.clone(), L400Authority::Exclude),
                ("*PUBLIC".into(), L400Authority::Exclude),
            ]
            .into(),
        )
        .map_or(8, |()| 0)
    })
}
fn ops() -> RuntimeOps {
    RuntimeOps {
        initialized: cob_is_initialized,
        init: cob_init,
        tidy: cob_tidy,
    }
}
fn payload() -> Vec<u8> {
    let mut b = Vec::new();
    for (name, source) in generated() {
        b.extend_from_slice(&(name.len() as u32).to_le_bytes());
        b.extend_from_slice(name.as_bytes());
        b.extend_from_slice(&(source.len() as u32).to_le_bytes());
        b.extend_from_slice(source.as_bytes());
    }
    for source in [
        include_bytes!("fixture/post.cob").as_slice(),
        include_bytes!("fixture/read.cob").as_slice(),
        include_bytes!("fixture/consumer.cob").as_slice(),
        include_bytes!("../../../../../include/l400_service_cobol_v1.h").as_slice(),
        include_bytes!("../../../../../include/l400_service_v1.h").as_slice(),
        include_bytes!("../../../../../../format_bindings/include/l400_format_v1.h").as_slice(),
    ] {
        b.extend_from_slice(&(source.len() as u32).to_le_bytes());
        b.extend_from_slice(source);
    }
    b
}
fn binder(runtime: &Runtime, f: &Fixture) -> (Binder<Instance>, Descriptor) {
    let d = Descriptor::local(
        "COBSTATE".into(),
        "gnucobol-3.2-text-v1".into(),
        vec![post(), read()],
    );
    // SAFETY: linked generated shims and IS INITIAL modules, explicit state records;
    // all libcob usage in this isolated test follows the owned same-thread runtime.
    let r = unsafe {
        registry(
            runtime,
            d.clone(),
            payload(),
            state(),
            vec![
                Definition {
                    native: c::Definition {
                        contract: post(),
                        entry: cob_post_v1,
                    },
                    module: "COBE2POST".into(),
                },
                Definition {
                    native: c::Definition {
                        contract: read(),
                        entry: cob_read_v1,
                    },
                    module: "COBE2READ".into(),
                },
            ],
        )
    }
    .unwrap();
    std::fs::write(f.root.path().join("APP/COUNTER"), r.artifact().unwrap()).unwrap();
    (Binder::new(2, 2, vec![r]).unwrap(), d)
}
fn consumer(
    runtime: &Runtime,
    b: &Binder<Instance>,
    o: &Owner,
    j: &Job<Instance>,
    d: &Descriptor,
) -> (Procedure<Instance>, Procedure<Instance>) {
    let s = b.bind(o, j, "APP/COUNTER", d).unwrap();
    let post = s.resolve(&post()).unwrap();
    let read = s.resolve(&read()).unwrap();
    let pf = FrameLayout::new(super::post()).unwrap();
    let rf = FrameLayout::new(super::read()).unwrap();
    let code = runtime
        .run("COBE2CLIENT", || {
            with_host(b, o, j, &post, &pf, |post| {
                with_host(b, o, j, &read, &rf, |read| {
                    let post = post as *const Host;
                    let read = read as *const Host;
                    // SAFETY: live borrowed host POINTER fields, linked IS INITIAL native consumer.
                    unsafe { COBE2CLIENT(&post, &read) }
                })
            })
        })
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(code, 0);
    (post, read)
}
fn frame(layout: &FrameLayout, delta: &str, note: &str) -> Vec<u8> {
    let mut v = layout.record.decode(&layout.record.initialize()).unwrap();
    v.insert("P0".into(), delta.into());
    v.insert("P1".into(), note.into());
    layout.encode(&v).unwrap()
}
fn call(
    b: &Binder<Instance>,
    o: &Owner,
    j: &Job<Instance>,
    p: &Procedure<Instance>,
    layout: &FrameLayout,
    bytes: &mut [u8],
) -> u32 {
    with_host(b, o, j, p, layout, |h| {
        let host = h as *const Host;
        let n = bytes.len() as u32;
        // SAFETY: borrowed pointer field, exact-size writable frame and uint32 length.
        unsafe { l400_service_cobol_call_v1(&host, bytes.as_mut_ptr(), &n) }
    })
    .unwrap()
}
#[test]
fn real_cobol_producer_consumer_e2_revocation_drain_and_two_owned_runtime_cycles() {
    let _serial = LIFECYCLE_TEST.lock().unwrap();
    // SAFETY: existing linked libcob, isolated same-thread fixture, no other users.
    let mut runtime = unsafe { Runtime::initialize(ops()) }.unwrap();
    let f = Fixture::new();
    let (b, d) = binder(&runtime, &f);
    let o0 = f.owner(0);
    let j0 = b.open(&o0).unwrap();
    let (p0, r0) = consumer(&runtime, &b, &o0, &j0, &d);
    let o1 = f.owner(1);
    let j1 = b.open(&o1).unwrap();
    consumer(&runtime, &b, &o1, &j1, &d);
    let pf = FrameLayout::new(post()).unwrap();
    let mut bad = frame(&pf, "0.01", "invalid ");
    bad[0] ^= 1;
    let before = bad.clone();
    assert_eq!(
        call(&b, &o0, &j0, &p0, &pf, &mut bad),
        c::Status::Contract as u32
    );
    assert_eq!(bad, before);
    let mut bad = frame(&pf, "0.001", "invalid ");
    let before = bad.clone();
    assert_eq!(
        call(&b, &o0, &j0, &p0, &pf, &mut bad),
        c::Status::Input as u32
    );
    assert_eq!(bad, before);
    REVOKE.with_borrow_mut(|v| {
        *v = Some((
            f.root.path().join("APP/COUNTER"),
            o0.identity.profile.clone(),
        ))
    });
    let mut bytes = frame(&pf, "0.01", "revoke  ");
    let before = bytes.clone();
    assert_eq!(
        call(&b, &o0, &j0, &p0, &pf, &mut bytes),
        c::Status::Denied as u32
    );
    assert_eq!(bytes, before);
    REVOKE.with_borrow_mut(|v| *v = None);
    f.rights("APP/COUNTER", L400Authority::Use);
    let rf = FrameLayout::new(read()).unwrap();
    let mut out = rf.initialize();
    assert_eq!(call(&b, &o0, &j0, &r0, &rf, &mut out), 0);
    assert_eq!(rf.decode(&out).unwrap()["RESULT"], "9007199254740992.06");
    let mut bad_value = frame(&pf, "0.01", "badval  ");
    let saved = bad_value.clone();
    assert_eq!(
        call(&b, &o0, &j0, &p0, &pf, &mut bad_value),
        c::Status::Provider as u32
    );
    assert_eq!(bad_value, saved);
    let mut out = rf.initialize();
    assert_eq!(call(&b, &o0, &j0, &r0, &rf, &mut out), 0);
    assert_eq!(rf.decode(&out).unwrap()["RESULT"], "9007199254740992.07");
    assert!(matches!(runtime.close(), Err(Error::Busy)));
    let mut after = frame(&pf, "0.01", "closed  ");
    let before = after.clone();
    assert_eq!(
        call(&b, &o0, &j0, &p0, &pf, &mut after),
        c::Status::Provider as u32
    );
    assert_eq!(after, before);
    let first = b.close(&o0, &j0).unwrap().pop().unwrap();
    let second = b.close(&o1, &j1).unwrap().pop().unwrap();
    let first_values = first.state().unwrap();
    let second_values = second.state().unwrap();
    assert_eq!(first_values["COUNT"], "4");
    assert_eq!(second_values["COUNT"], "2");
    assert!(matches!(runtime.close(), Err(Error::Busy)));
    drop(first);
    assert!(matches!(runtime.close(), Err(Error::Busy)));
    drop(second);
    runtime.close().unwrap();
    assert_eq!(unsafe { cob_is_initialized() }, 0);
    // Explicit new owned cycle, code remains linked; old registry cannot adopt it.
    let mut next = unsafe { Runtime::initialize(ops()) }.unwrap();
    let old = b.open(&o0).unwrap();
    assert!(b.bind(&o0, &old, "APP/COUNTER", &d).is_err());
    b.close(&o0, &old).unwrap();
    let (next_b, next_d) = binder(&next, &f);
    let next_j = next_b.open(&o0).unwrap();
    consumer(&next, &next_b, &o0, &next_j, &next_d);
    let state = next_b.close(&o0, &next_j).unwrap().pop().unwrap();
    let fresh_values = state.state().unwrap();
    assert_eq!(fresh_values["TOTAL"], "9007199254740992.05");
    drop(state);
    next.close().unwrap();
    assert_eq!(unsafe { cob_is_initialized() }, 0);
    if let Some(dir) = std::env::var_os("L400_NATIVE_EVIDENCE_DIR") {
        let label = std::env::var("L400_SERVICE_TEST_LABEL").unwrap_or_else(|_| "native".into());
        assert!(
            label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        );
        let trace = serde_json::json!({"native_programs":["COBE2CLIENT","COBE2POST","COBE2READ"],"first_job_after_revocation":first_values,"second_job":second_values,"explicit_second_runtime_fresh_job":fresh_values,"owned_init_tidy_cycles":2,"initialized_after_each_tidy":0,"invalid_contract_status":2,"invalid_numeric_input_status":3,"revocation_status":6,"VALUE_modification_rejected_status":5,"runtime_draining_refusal":5,"caller_frame_unchanged_on_all_errors":true,"old_registry_did_not_adopt_new_runtime":true,"global_ws_local_field_observed_one_each_call":true,"consumer_and_producers":"real statically linked GnuCOBOL, no interpreter/mock","XML":"not executed/qualified; libxml warning preserved"});
        std::fs::write(
            std::path::PathBuf::from(dir).join(format!("real-cobol-trace-{label}.json")),
            serde_json::to_vec_pretty(&trace).unwrap(),
        )
        .unwrap();
    }
}
