//! Own reviewed statically compiled producer bodies; no interpreter/loader.
use super::*;
pub(super) type Hook = Arc<dyn Fn() + Send + Sync>;
pub(super) struct Counter {
    pub role: &'static str,
    pub entries: u16,
    pub total: i16,
    pub hook: Option<Hook>,
    pub fail: bool,
}
pub(super) fn leaf(
    state: &mut Counter,
    args: &mut Arguments<'_>,
    context: &mut Context<'_, '_, Counter>,
) -> Result<Option<String>, String> {
    context.work(2)?;
    let amount: i16 = args.get(0)?.parse().map_err(|_| "Native input")?;
    state.total = state.total.checked_add(amount).ok_or("Native overflow")?;
    state.entries += 1;
    if let Some(hook) = &state.hook {
        hook();
    }
    if state.fail {
        return Err("private-native-error-marker".into());
    }
    args.set(1, state.total.to_string())?;
    Ok(Some(state.total.to_string()))
}
pub(super) fn middle(
    state: &mut Counter,
    args: &mut Arguments<'_>,
    context: &mut Context<'_, '_, Counter>,
) -> Result<Option<String>, String> {
    context.work(1)?;
    state.entries += 1;
    let amount = args.get(0)?.to_owned();
    let mut result = None;
    context.invoke("ADD", &[&amount], |reply| result = reply.result)?;
    context.invoke("ADD", &["1"], |reply| result = reply.result)?;
    args.set(1, result.clone().ok_or("Native missing reply")?)?;
    Ok(result)
}
pub(super) fn root(
    state: &mut Counter,
    args: &mut Arguments<'_>,
    context: &mut Context<'_, '_, Counter>,
) -> Result<Option<String>, String> {
    context.work(1)?;
    state.entries += 1;
    let amount = args.get(0)?.to_owned();
    let mut result = None;
    context.invoke("MIDDLE", &[&amount], |reply| result = reply.result)?;
    context.invoke("DIRECT", &["1"], |reply| result = reply.result)?;
    args.set(1, result.clone().ok_or("Native missing reply")?)?;
    Ok(result)
}
pub(super) fn catches_invalid_import(
    state: &mut Counter,
    args: &mut Arguments<'_>,
    context: &mut Context<'_, '_, Counter>,
) -> Result<Option<String>, String> {
    state.entries += 1;
    let _rejected = context.invoke("UNDECLARED", &[], |_| {});
    args.set(1, "99".into())?;
    Ok(Some("99".into()))
}
pub(super) fn catches_budget_failure(
    state: &mut Counter,
    args: &mut Arguments<'_>,
    context: &mut Context<'_, '_, Counter>,
) -> Result<Option<String>, String> {
    state.entries += 1;
    let _rejected = context.work(u64::MAX);
    args.set(1, "99".into())?;
    Ok(Some("99".into()))
}
