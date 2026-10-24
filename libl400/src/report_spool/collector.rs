//! Bounded sequential record collection, with a borrowed native callback context.
use super::*;
use std::{
    ffi::c_void,
    panic::{AssertUnwindSafe, catch_unwind},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum RecordRole {
    Header = 1,
    Detail = 2,
}
/// Borrowed, same-thread, non-reentrant context. Native code must not modify,
/// retain or use this descriptor after with_native returns. Not a job capability.
#[repr(C)]
pub struct NativeContext {
    pub abi_version: u32,
    reserved: u32,
    data: *mut c_void,
    emit: Option<unsafe extern "C" fn(*mut c_void, u32, *const u8, u32) -> u32>,
}
pub struct ReportCollector<'a> {
    file: &'a CompiledFile,
    plan: &'a ReportPlan,
    header: Option<Vec<u8>>,
    rows: Vec<Vec<u8>>,
    bytes: usize,
    failure: Option<String>,
    native_complete: bool,
}
impl<'a> ReportCollector<'a> {
    pub fn new(file: &'a CompiledFile, plan: &'a ReportPlan) -> io::Result<Self> {
        if file.printer().is_none() {
            return Err(invalid("Collector requires a compiled PRTF"));
        }
        if !file.records().contains_key(&plan.detail)
            || plan
                .header
                .as_ref()
                .is_some_and(|n| !file.records().contains_key(n))
        {
            return Err(invalid("Collector format unavailable"));
        }
        Ok(Self {
            file,
            plan,
            header: None,
            rows: vec![],
            bytes: 0,
            failure: None,
            native_complete: true,
        })
    }
    pub(super) fn fail<T>(&mut self, message: impl ToString) -> io::Result<T> {
        if self.failure.is_none() {
            self.failure = Some(message.to_string());
        }
        Err(invalid(self.failure.as_ref().unwrap()))
    }
    pub(super) fn binding(&self, role: RecordRole) -> io::Result<&l400_format_file::RecordBinding> {
        let name = match role {
            RecordRole::Header => self
                .plan
                .header
                .as_deref()
                .ok_or_else(|| invalid("Report has no header"))?,
            RecordRole::Detail => &self.plan.detail,
        };
        self.file
            .records()
            .get(name)
            .ok_or_else(|| invalid("Report format missing"))
    }
    /// Known producer errors poison the whole report; earlier records never
    /// become a successful partial report, even if native code ignores status.
    pub fn push(&mut self, role: RecordRole, record: &[u8]) -> io::Result<()> {
        if let Some(error) = &self.failure {
            return Err(invalid(error));
        }
        if (role == RecordRole::Header && (self.header.is_some() || !self.rows.is_empty()))
            || (role == RecordRole::Detail && self.plan.header.is_some() && self.header.is_none())
        {
            return self.fail("Header must precede details and may occur only once");
        }
        if self.rows.len() >= 10000 && role == RecordRole::Detail {
            return self.fail("Report exceeds10000 detail records");
        }
        let Some(bytes) = self
            .bytes
            .checked_add(record.len())
            .filter(|n| *n <= MAX_INPUT)
        else {
            return self.fail("Encoded report inputs exceed4MiB");
        };
        let valid = self
            .binding(role)
            .and_then(|binding| binding.decode(record).map(|_| ()).map_err(invalid));
        if let Err(error) = valid {
            return self.fail(error);
        }
        match role {
            RecordRole::Header => self.header = Some(record.to_vec()),
            RecordRole::Detail => self.rows.push(record.to_vec()),
        };
        self.bytes = bytes;
        Ok(())
    }
    /// Execute one ordinary native producer while the context is borrowed. It
    /// may emit records only. No RuntimeSession or output authority is exposed.
    ///
    /// The closure must uphold the native descriptor's safety contract whenever
    /// passing its pointer across an FFI boundary. A nonzero producer result or
    /// ignored callback error prevents finish. Rust unwinding leaves it incomplete.
    pub fn with_native(
        &mut self,
        call: impl FnOnce(*const NativeContext) -> i32,
    ) -> io::Result<()> {
        if self.failure.is_some() || !self.native_complete {
            return self.fail("Report producer already failed or incomplete");
        }
        self.native_complete = false;
        let context = NativeContext {
            abi_version: 1,
            reserved: 0,
            data: (self as *mut Self).cast(),
            emit: Some(emit),
        };
        let result = call(&context);
        if result != 0 {
            return self.fail(format!("Native report producer returned {result}"));
        }
        self.native_complete = true;
        if let Some(error) = &self.failure {
            return Err(invalid(error));
        }
        Ok(())
    }
    pub fn finish(self) -> io::Result<PreparedReport> {
        if let Some(error) = self.failure {
            return Err(invalid(error));
        }
        if !self.native_complete {
            return Err(invalid("Report producer did not complete"));
        }
        PreparedReport::prepare(self.file, self.plan, self.header.as_deref(), &self.rows)
    }
}
unsafe extern "C" fn emit(data: *mut c_void, role: u32, bytes: *const u8, len: u32) -> u32 {
    // Descriptor ownership and same-thread/non-reentrancy are the native caller
    // contract, as with the existing borrowed COBSQL2 context. No pointer retained.
    let owner = unsafe { &mut *data.cast::<ReportCollector<'_>>() };
    let result = catch_unwind(AssertUnwindSafe(|| {
        let role = match role {
            1 => RecordRole::Header,
            2 => RecordRole::Detail,
            _ => return owner.fail("Unknown report record role"),
        };
        if bytes.is_null() || len == 0 || len as usize > MAX_INPUT {
            return owner.fail("Invalid report record span");
        }
        let record = unsafe { std::slice::from_raw_parts(bytes, len as usize) };
        owner.push(role, record)
    }));
    match result {
        Ok(Ok(())) => 0,
        Ok(Err(_)) => 1,
        Err(_) => {
            let _: io::Result<()> = owner.fail("Report callback failed");
            1
        }
    }
}

#[cfg(test)]
mod tests;
