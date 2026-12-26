//! Non-serializable observation from an actual PostgreSQL close, never Ended authority.
#[derive(Clone, Copy)]
pub(crate) struct Facts {
    pub(crate) cancel: &'static str,
    pub(crate) driver: &'static str,
    pub(crate) handle: &'static str,
    pub(crate) result: &'static str,
}
pub(crate) struct SqlCloseObservation {
    origin: super::data_authority::DataOrigin,
    facts: Facts,
}
impl From<crate::postgres::CloseWitness> for SqlCloseObservation {
    fn from(witness: crate::postgres::CloseWitness) -> Self {
        let (origin, facts) = witness.into_parts();
        Self { origin, facts }
    }
}
impl SqlCloseObservation {
    pub(super) fn diagnostic(
        &self,
        viewer: &super::Session,
        session: &str,
        uid: u32,
    ) -> std::io::Result<Option<Facts>> {
        Ok(self
            .origin
            .matches(viewer, session, uid)?
            .then_some(self.facts))
    }
}
pub(super) fn append(table: &mut super::ResultTable, facts: Option<Facts>) {
    let rows = [
        (
            "SQL_LOCAL_CLOSE_AT_BOUNDARY",
            facts.map_or("NOT_RECORDED", |f| f.result),
        ),
        (
            "SQL_CANCEL_AT_BOUNDARY",
            facts.map_or("NOT_RECORDED", |f| f.cancel),
        ),
        (
            "SQL_DRIVER_AT_BOUNDARY",
            facts.map_or("NOT_RECORDED", |f| f.driver),
        ),
        (
            "SQL_JOIN_HANDLE_AT_BOUNDARY",
            facts.map_or("NOT_RECORDED", |f| f.handle),
        ),
        ("SQL_BACKEND_EXIT", "NOT_OBSERVED"),
        ("SQL_TRANSACTION_OUTCOME", "UNKNOWN"),
    ];
    table.rows.extend(
        rows.into_iter()
            .map(|(name, value)| vec![Some(name.into()), Some(value.into())]),
    );
}
