use super::*;
/// Explicit existing command session, injectable for in-process fixtures only.
/// Implementations must not retry a lost request or substitute another identity.
pub trait Transport {
    fn command(&mut self, name: &str, args: &[String]) -> io::Result<Response>;
}
/// Whole configured report program. Uses current catalog authority and exact
/// reviewed definition before native entry. No socket discovery, replay or Drop work.
pub fn run_with_transport(
    config: &Config,
    key: &str,
    transport: &mut impl Transport,
    entry: impl FnOnce(*const *const NativeContext) -> i32,
) -> io::Result<SpoolReceipt> {
    config.encode()?; // bounded profile also applies to directly constructed Rust values
    let (expected, plan) = config.validate()?;
    if !token(key) {
        return Err(invalid(
            "Submission key requires 1..128 printable ASCII bytes",
        ));
    }
    let printer = CatalogedPrinter::resolve_with(&expected.file().to_string(), |args| {
        command(transport, "L400DSPPRT", args)
    })?;
    if printer.model().manifest() != expected.manifest() {
        return Err(invalid(
            "Compiled PRTF definition changed; recompile before entering producer",
        ));
    }
    let mut report = printer.run_native(&plan, entry)?;
    let fields = report.catalog_args(&printer, &config.outq, key, &config.name)?;
    let response = command(transport, "L400PRTF", &fields).map_err(|_| unconfirmed())?;
    report.receipt(response, &config.outq, &config.name, |receipt, caller| {
        review_previous(transport, key, receipt, caller, report.text())
    })
}

// An explicit second batch invocation may encounter a previous job's receipt.
// Recheck the original queue, key and producer under *current* authority.
// Never submit a second write, including on a lost or malformed response.
pub(super) fn review_previous(
    transport: &mut impl Transport,
    key: &str,
    receipt: &SpoolReceipt,
    caller: &crate::service::SessionInfo,
    text: &str,
) -> io::Result<()> {
    let number = receipt.number.to_string();
    let state = format!("{:?}", receipt.state);
    let args = [
        format!("SPLF({number})"),
        format!(
            "OUTQID({})",
            crate::cl::quote_value(&receipt.queue.object_id)
        ),
        format!("KEY({})", crate::cl::quote_value(key)),
    ];
    let response = command(transport, "DSPSPLF", &args)?;
    let [table] = response.tables.as_slice() else {
        return Err(unconfirmed());
    };
    let [row] = table.rows.as_slice() else {
        return Err(unconfirmed());
    };
    let actual = response.session.as_ref().ok_or_else(unconfirmed)?;
    if !response.succeeded()
        || actual.uid != caller.uid
        || actual.profile != caller.profile
        || actual.job_id != caller.job_id
        || table.columns != ["NUMBER", "CONTENT", "SHA256", "STATE"]
        || row.iter().map(Option::as_deref).ne([
            Some(number.as_str()),
            Some(text),
            Some(receipt.digest.as_str()),
            Some(state.as_str()),
        ])
    {
        return Err(unconfirmed());
    }
    Ok(())
}
fn command(transport: &mut impl Transport, name: &str, args: &[String]) -> io::Result<Response> {
    let response = transport.command(name, args)?;
    if response.version != crate::service::PROTOCOL_VERSION {
        return Err(invalid("Unsupported job response version"));
    }
    Ok(response)
}
struct Inherited(std::ffi::OsString);
impl Transport for Inherited {
    fn command(&mut self, name: &str, args: &[String]) -> io::Result<Response> {
        crate::ffi::execute_inherited_command(&self.0, name, args).map_err(io::Error::other)
    }
}
/// Use only the inherited authenticated command channel; no connection or retry fallback.
pub fn run_inherited(
    config: &Config,
    key: &str,
    entry: impl FnOnce(*const *const NativeContext) -> i32,
) -> io::Result<SpoolReceipt> {
    let descriptor = std::env::var_os("L400_RUNTIME_FD").ok_or_else(|| {
        invalid("Report program requires inherited authenticated job channel; no socket fallback")
    })?;
    run_with_transport(config, key, &mut Inherited(descriptor), |context| {
        let result = entry(context);
        if crate::ffi::l400_last_cpf_code() != 0 {
            1
        } else {
            result
        }
    })
}
type Entry = unsafe extern "C" fn(*const *const NativeContext) -> i32;
/// Register the borrowed report context in a generated main. Inherited job only.
/// # Safety
/// Configuration/key spans are readable for their lengths. Entry follows the
/// existing record ABI1, same thread, no retention or mutation of borrowed context.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_prtf_program_run_v1(
    config: *const u8,
    config_len: usize,
    key: *const u8,
    key_len: usize,
    entry: Option<Entry>,
) -> i32 {
    let result = (|| -> io::Result<SpoolReceipt> {
        if config.is_null()
            || key.is_null()
            || config_len == 0
            || config_len > MAX_CONFIG_BYTES
            || key_len == 0
            || key_len > 128
        {
            return Err(invalid("Invalid PRTFPGM1 entry span"));
        }
        let config = Config::decode(unsafe { std::slice::from_raw_parts(config, config_len) })?;
        let key = std::str::from_utf8(unsafe { std::slice::from_raw_parts(key, key_len) })
            .map_err(invalid)?;
        let entry = entry.ok_or_else(|| invalid("Missing PRTFPGM1 native entry"))?;
        run_inherited(&config, key, |context| unsafe { entry(context) })
    })();
    match result {
        Ok(_) => 0,
        Err(e) => {
            if crate::ffi::l400_last_cpf_code() == 0 {
                crate::ffi::set_last_cpf("CPF0001");
            }
            eprintln!("PRTFPGM1: {e}");
            1
        }
    }
}
