use super::*;
use crate::{auth::L400Authority, service::activation::tests::Fixture};
#[repr(C)]
#[derive(Debug)]
struct State {
    total: i16,
    count: i16,
}
unsafe extern "C" {
    fn fixture_post_v1(state: *mut c_void, call: *const Call) -> u32;
    fn fixture_read_v1(state: *mut c_void, call: *const Call) -> u32;
    fn fixture_bad_metadata(state: *mut c_void, call: *const Call) -> u32;
    fn fixture_bad_return(state: *mut c_void, call: *const Call) -> u32;
    fn fixture_error_after_effect(state: *mut c_void, call: *const Call) -> u32;
    fn fixture_c_consumer(post: *const Host, read: *const Host) -> u32;
    fn fixture_echo_v1(state: *mut c_void, call: *const Call) -> u32;
    fn fixture_echo_consumer(host: *const Host) -> u32;

}
fn payload() -> Vec<u8> {
    let mut data = Vec::new();
    for source in [
        include_bytes!("fixture.c").as_slice(),
        include_bytes!("fixture_post.h").as_slice(),
        include_bytes!("fixture_read.h").as_slice(),
        include_bytes!("fixture_echo.h").as_slice(),
        include_bytes!("../../../../../include/l400_service_v1.h").as_slice(),
    ] {
        data.extend_from_slice(&(source.len() as u32).to_le_bytes());
        data.extend_from_slice(source);
    }
    data
}
fn setup(entry: NativeEntry) -> (Fixture, Binder<Provider<State>>, Descriptor) {
    let f = Fixture::new();
    let descriptor = Descriptor::local(
        "CCOUNTER".into(),
        "fixture-c11-abi1".into(),
        vec![post(), read()],
    );
    // SAFETY: linked C fixture understands repr(C) State, bounded spans and no
    // retained pointers/unwind. Negative fixtures change metadata/text only.
    let registry = unsafe {
        registry(
            descriptor.clone(),
            payload(),
            vec![
                Definition {
                    contract: post(),
                    entry,
                },
                Definition {
                    contract: read(),
                    entry: fixture_read_v1,
                },
            ],
            || Ok(State { total: 0, count: 0 }),
        )
    }
    .unwrap();
    std::fs::write(
        f.root.path().join("APP/COUNTER"),
        registry.artifact().unwrap(),
    )
    .unwrap();
    let binder = Binder::new(2, 2, vec![registry]).unwrap();
    (f, binder, descriptor)
}
struct Frame {
    signature: String,
    delta: Vec<u8>,
    note: [u8; 8],
    receipt: [u8; 6],
    result: [u8; 6],
    inputs: [Input; 2],
    outputs: [Output; 2],
    returned: Output,
}
impl Frame {
    fn new() -> Self {
        Self {
            signature: post().signature().unwrap(),
            delta: b"2".to_vec(),
            note: *b"first   ",
            receipt: [165; 6],
            result: [165; 6],
            inputs: [Input {
                formal: 0,
                data: ptr::null(),
                length: 0,
            }; 2],
            outputs: [Output {
                formal: 0,
                data: ptr::null_mut(),
                capacity: 0,
                length: 0,
            }; 2],
            returned: Output {
                formal: u32::MAX,
                data: ptr::null_mut(),
                capacity: 6,
                length: 99,
            },
        }
    }
    fn call(&mut self) -> Call {
        self.inputs = [
            Input {
                formal: 0,
                data: self.delta.as_ptr(),
                length: self.delta.len() as u32,
            },
            Input {
                formal: 1,
                data: self.note.as_ptr(),
                length: 8,
            },
        ];
        self.outputs = [
            Output {
                formal: 1,
                data: self.note.as_mut_ptr(),
                capacity: 8,
                length: 77,
            },
            Output {
                formal: 2,
                data: self.receipt.as_mut_ptr(),
                capacity: 6,
                length: 88,
            },
        ];
        self.returned = Output {
            formal: u32::MAX,
            data: self.result.as_mut_ptr(),
            capacity: 6,
            length: 99,
        };
        Call {
            abi_version: 1,
            signature: self.signature.as_ptr(),
            signature_length: self.signature.len() as u32,
            inputs: self.inputs.as_ptr(),
            input_count: 2,
            outputs: self.outputs.as_mut_ptr(),
            output_count: 2,
            result: &mut self.returned,
        }
    }
    fn unchanged(&self) {
        assert_eq!(self.note, *b"first   ");
        assert_eq!(self.receipt, [165; 6]);
        assert_eq!(self.result, [165; 6]);
        assert_eq!(self.outputs[0].length, 77);
        assert_eq!(self.outputs[1].length, 88);
        assert_eq!(self.returned.length, 99);
    }
}
#[test]
fn compiled_c_producer_and_c_consumer_share_e2_state_via_real_binder_and_generated_headers() {
    let (f, b, d) = setup(fixture_post_v1);
    for n in 0..2 {
        let o = f.owner(n);
        let j = b.open(&o).unwrap();
        let s = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
        let post = s.resolve(&post()).unwrap();
        let read = s.resolve(&read()).unwrap();
        let rc = with_host(&b, &o, &j, &post, |post| {
            with_host(&b, &o, &j, &read, |read| {
                // SAFETY: both borrowed host contexts and C-owned spans remain live.
                unsafe { fixture_c_consumer(post, read) }
            })
        });
        assert_eq!(rc, 0);
        let state = b.close(&o, &j).unwrap().pop().unwrap().into_inner();
        assert_eq!((state.total, state.count), (5, 2));
    }
}
#[test]
fn c_caller_rejects_bad_contract_input_descriptor_and_null_before_native_entry() {
    let (f, b, d) = setup(fixture_post_v1);
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let s = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let p = s.resolve(&post()).unwrap();
    for case in 0..6 {
        let mut frame = Frame::new();
        let mut call = frame.call();
        let expected = match case {
            0 => {
                call.abi_version = 99;
                Status::Contract
            }
            1 => {
                call.signature = b"wrong".as_ptr();
                call.signature_length = 5;
                Status::Contract
            }
            2 => {
                call.inputs = ptr::null();
                Status::Argument
            }
            3 => {
                frame.inputs[0].length = 0;
                Status::Input
            }
            4 => {
                frame.outputs[0].formal = 9;
                Status::Argument
            }
            _ => {
                call.result = ptr::null_mut();
                Status::Argument
            }
        };
        let rc = with_host(&b, &o, &j, &p, |host| {
            // SAFETY: all non-NULL spans are valid, live and bounded.
            unsafe { (host.invoke)(host.context, &call) }
        });
        assert_eq!(rc, expected as u32);
        frame.unchanged();
    }
    assert_eq!(
        b.close(&o, &j).unwrap().pop().unwrap().into_inner().count,
        0
    );
}
#[test]
fn c_caller_capacity_or_overlapping_written_ranges_leave_all_bytes_and_lengths_intact() {
    let (f, b, d) = setup(fixture_post_v1);
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let s = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let p = s.resolve(&post()).unwrap();
    for small in [true, false] {
        let mut frame = Frame::new();
        let call = frame.call();
        if small {
            frame.outputs[0].capacity = 1;
        } else {
            frame.outputs[1].data = frame.note.as_mut_ptr();
        }
        let rc = with_host(&b, &o, &j, &p, |h| {
            // SAFETY: spans valid; overlap is detected before any write.
            unsafe { (h.invoke)(h.context, &call) }
        });
        assert_eq!(
            rc,
            if small {
                Status::Capacity as u32
            } else {
                Status::Argument as u32
            }
        );
        frame.unchanged();
    }
    assert_eq!(
        b.close(&o, &j).unwrap().pop().unwrap().into_inner().count,
        2
    );
}
#[test]
fn incompatible_c_provider_metadata_return_or_error_never_gets_caller_copyout() {
    for entry in [
        fixture_bad_metadata as NativeEntry,
        fixture_bad_return,
        fixture_error_after_effect,
    ] {
        let (f, b, d) = setup(entry);
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let s = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
        let p = s.resolve(&post()).unwrap();
        let mut frame = Frame::new();
        let call = frame.call();
        let rc = with_host(&b, &o, &j, &p, |h| {
            // SAFETY: owned spans; C modifies only owned metadata/text, no invalid memory access.
            unsafe { (h.invoke)(h.context, &call) }
        });
        assert_eq!(rc, Status::Provider as u32);
        frame.unchanged();
        let state = b.close(&o, &j).unwrap().pop().unwrap().into_inner();
        assert_eq!((state.total, state.count), (2, 1));
    }
}
#[test]
fn final_c_acceptance_rechecks_authority_after_staging_without_replaying_native_code() {
    let (f, b, d) = setup(fixture_post_v1);
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let s = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let p = s.resolve(&post()).unwrap();
    let mut wire = [0; 1024];
    let n = b.invoke(&o, &j, &p, &["2", "first   "], &mut wire).unwrap();
    let reply = p.decode_reply(&wire[..n]).unwrap();
    let mut frame = Frame::new();
    let call = frame.call();
    // SAFETY: valid owned descriptors remain live through this staged acceptance.
    let caller = unsafe { caller(&call, &post()) }.unwrap_or_else(|s| panic!("status{s}"));
    f.rights("APP/COUNTER", L400Authority::Exclude);
    let context = Context {
        binder: &b,
        owner: &o,
        job: &j,
        procedure: &p,
    };
    // SAFETY: staged reply came from the actual C provider and owned live spans.
    assert_eq!(
        unsafe { complete(&context, caller, reply) },
        Status::Denied as u32
    );
    frame.unchanged();
    f.rights("APP/COUNTER", L400Authority::Use);
    assert_eq!(
        b.close(&o, &j).unwrap().pop().unwrap().into_inner().count,
        1
    );
}
#[test]
fn c_host_keeps_foreign_job_and_closed_bindings_out_without_creating_context_or_access() {
    let (f, b, d) = setup(fixture_post_v1);
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let s = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let p = s.resolve(&post()).unwrap();
    let other = f.owner(1);
    let other_job = b.open(&other).unwrap();
    let mut frame = Frame::new();
    let call = frame.call();
    let rc = with_host(&b, &other, &other_job, &p, |h| {
        // SAFETY: valid borrowed context/spans; ownership rejection expected.
        unsafe { (h.invoke)(h.context, &call) }
    });
    assert_eq!(rc, Status::Denied as u32);
    frame.unchanged();
    b.close(&o, &j).unwrap();
    let rc = with_host(&b, &o, &j, &p, |h| {
        // SAFETY: expired binding is a checked logical handle, context itself is live.
        unsafe { (h.invoke)(h.context, &call) }
    });
    assert_eq!(rc, Status::State as u32);
    frame.unchanged();
}

#[test]
fn compiled_c_roundtrips_canonical_decimal_beyond_double_and_indicator_with_checked_copyout() {
    let f = Fixture::new();
    let o = f.owner(0);
    let e = echo();
    let d = Descriptor::local("CCANON".into(), "fixture-c11-abi1".into(), vec![e.clone()]);
    // SAFETY: linked C callback uses repr(C) State and bounded owned text spans.
    let r = unsafe {
        registry(
            d.clone(),
            payload(),
            vec![Definition {
                contract: e.clone(),
                entry: fixture_echo_v1,
            }],
            || Ok(State { total: 0, count: 0 }),
        )
    }
    .unwrap();
    std::fs::write(f.root.path().join("APP/COUNTER"), r.artifact().unwrap()).unwrap();
    let b = Binder::new(1, 1, vec![r]).unwrap();
    let j = b.open(&o).unwrap();
    let p = b
        .bind(&o, &j, "APP/COUNTER", &d)
        .unwrap()
        .resolve(&e)
        .unwrap();
    let rc = with_host(&b, &o, &j, &p, |h| {
        // SAFETY: borrowed host and C-owned spans remain live.
        unsafe { fixture_echo_consumer(h) }
    });
    assert_eq!(rc, 0);
    assert_eq!(
        b.close(&o, &j).unwrap().pop().unwrap().into_inner().count,
        1
    );
}
