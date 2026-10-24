use super::*;
use l400_rpg_frontend::{Diagnostic, native::service::Transfer};
unsafe extern "C" {
    fn l400_rpg_service_consumer(
        host: *const c::Host,
        policy: u32,
        expected_status: u32,
        expected: *const u8,
        length: u32,
        small: u32,
    ) -> u32;
}
#[test]
fn compiled_c_consumer_calls_real_rpg_procedures_with_exact_formal_copyout() {
    let (f, b, d) = setup();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let bound = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let post = bound.resolve(&d.exports[0]).unwrap();
    assert_eq!(
        d.exports[0].c_header("rpg_post").unwrap(),
        include_str!("rpg_post.h")
    );
    for expected in ["9007199254740992.04", "9007199254740992.05"] {
        let rc = c::with_host(&b, &o, &j, &post, |h| unsafe {
            // Linked C consumer owns all spans for the duration of this borrow.
            l400_rpg_service_consumer(h, 0, 0, expected.as_ptr(), expected.len() as u32, 0)
        });
        assert_eq!(rc, 0);
    }
    let count = bound.resolve(&d.exports[2]).unwrap();
    assert_eq!(call(&b, &o, &j, &count, &[]).result.as_deref(), Some("2"));
    let rc = c::with_host(&b, &o, &j, &post, |h| unsafe {
        l400_rpg_service_consumer(h, 1, 5, std::ptr::null(), 0, 0)
    });
    assert_eq!(rc, 5);
    let rc = c::with_host(&b, &o, &j, &post, |h| unsafe {
        l400_rpg_service_consumer(h, 0, 4, std::ptr::null(), 0, 1)
    });
    assert_eq!(rc, 4);
    assert_eq!(call(&b, &o, &j, &count, &[]).result.as_deref(), Some("4"));
    let read = bound.resolve(&d.exports[1]).unwrap();
    assert_eq!(
        call(&b, &o, &j, &read, &[]).result.as_deref(),
        Some("9007199254740992.07")
    );
}
thread_local! {
    pub(super) static REVOKE:std::cell::RefCell<Option<(std::path::PathBuf,String)>>=const{std::cell::RefCell::new(None)};
}
pub(super) struct Revoking(compiled::Service);
impl NativeService for Revoking {
    fn create() -> Result<Self, Diagnostic> {
        Ok(Self(compiled::Service::create()?))
    }
    fn signatures() -> Vec<Signature> {
        compiled::Service::signatures()
    }
    fn invoke(
        &mut self,
        expected: &Signature,
        inputs: &[&str],
        limits: ExecutionLimits,
    ) -> Result<Transfer, Diagnostic> {
        let result = self.0.invoke(expected, inputs, limits);
        if expected.name == "POST" {
            REVOKE.with_borrow(|c| {
                let (path, profile) = c.as_ref().unwrap();
                crate::auth::set_object_authorities(
                    path,
                    &[
                        (profile.clone(), L400Authority::Exclude),
                        ("*PUBLIC".into(), L400Authority::Exclude),
                    ]
                    .into(),
                )
                .unwrap();
            });
        }
        result
    }
}
#[test]
fn late_revocation_suppresses_real_c_copyout_and_diagnostic_without_undoing_rpg_effects() {
    for policy in [0, 1] {
        let f = Fixture::new();
        let d = descriptor();
        let r = registry::<Revoking>(d.clone(), payload(), ExecutionLimits::default()).unwrap();
        std::fs::write(f.root.path().join("APP/COUNTER"), r.artifact().unwrap()).unwrap();
        let b = Binder::new(1, 1, vec![r]).unwrap();
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let bound = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
        let post = bound.resolve(&d.exports[0]).unwrap();
        REVOKE.with_borrow_mut(|c| {
            *c = Some((
                f.root.path().join("APP/COUNTER"),
                o.identity.profile.clone(),
            ))
        });
        let rc = c::with_host(&b, &o, &j, &post, |h| unsafe {
            l400_rpg_service_consumer(h, policy, 6, std::ptr::null(), 0, 0)
        });
        assert_eq!(rc, 6);
        REVOKE.with_borrow_mut(|c| *c = None);
        f.rights("APP/COUNTER", L400Authority::Use);
        let count = bound.resolve(&d.exports[2]).unwrap();
        assert_eq!(call(&b, &o, &j, &count, &[]).result.as_deref(), Some("1"));
        let read = bound.resolve(&d.exports[1]).unwrap();
        assert_eq!(
            call(&b, &o, &j, &read, &[]).result.as_deref(),
            Some("9007199254740992.04")
        );
        assert_eq!(b.close(&o, &j).unwrap().len(), 1);
    }
}
