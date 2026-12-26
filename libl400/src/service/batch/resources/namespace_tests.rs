//! Namespace selection only; no Scheduler/UID provisioning or budget effects.
use super::*;
use crate::scheduler::{Snapshot, registry::Registry};
#[test]
fn budgets_use_snapshot_namespace_but_profiles_remain_explicit_qsys_and_bare_in_both_formats() {
    let old = Snapshot::default();
    let new = Registry::default();
    for scope in [Scope::Queue, Scope::Subsystem] {
        assert_eq!(target_key(&old, scope, "QSYS/lower").unwrap(), "lower");
        assert!(target_key(&old, scope, "APPA/WORK").is_err());
        assert_eq!(
            target_key(new.snapshot(), scope, "APPA/WORK").unwrap(),
            "APPA/WORK"
        );
        assert_eq!(
            target_key(new.snapshot(), scope, "APPB/WORK").unwrap(),
            "APPB/WORK"
        );
        for invalid in ["WORK", "QTEMP/WORK", "APPA/../WORK"] {
            assert!(target_key(new.snapshot(), scope, invalid).is_err());
        }
    }
    for state in [&old, new.snapshot()] {
        assert_eq!(
            target_key(state, Scope::Profile, "QSYS/OWNER").unwrap(),
            "OWNER"
        );
        for invalid in ["OWNER", "APPA/OWNER", "QTEMP/OWNER"] {
            assert!(target_key(state, Scope::Profile, invalid).is_err());
        }
    }
}
