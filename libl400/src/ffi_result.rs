//! Length-delimited ABI for COBOL and other callers with fixed character fields.
use crate::service::Response;
use std::cell::RefCell;

thread_local! {
    static RESULT: RefCell<Option<Response>> = const { RefCell::new(None) };
}

pub(crate) fn store(response: Response) {
    RESULT.with(|last| *last.borrow_mut() = Some(response));
}

// Display the cached command result once; never send another request.
pub(crate) fn print_message() {
    RESULT.with(|last| {
        if let Some(response) = last.borrow().as_ref() {
            println!("{} {}", response.code, response.message);
        }
    });
}

pub(crate) fn store_error(message: String) {
    store(Response {
        version: crate::service::PROTOCOL_VERSION,
        code: "CPF9898".into(),
        message,
        session: None,
        tables: vec![],
    });
}

// ABI statuses: 0 value, 1 SQL NULL, 2 no such result, 3 insufficient capacity,
// 4 invalid buffer. They deliberately do not change the command CPF status.
unsafe fn copy_value(
    value: Option<Option<&str>>,
    buffer: *mut u8,
    capacity: u32,
    length: *mut u32,
) -> u32 {
    if length.is_null() || (capacity != 0 && buffer.is_null()) {
        return 4;
    }
    unsafe { length.write(0) };
    let Some(value) = value else { return 2 };
    let Some(value) = value else { return 1 };
    let Ok(required) = u32::try_from(value.len()) else {
        return 4;
    };
    unsafe { length.write(required) };
    if required > capacity {
        return 3;
    }
    if capacity != 0 {
        // No partial values or partial UTF-8 characters are ever returned.
        unsafe {
            std::ptr::copy_nonoverlapping(value.as_ptr(), buffer, value.len());
            std::ptr::write_bytes(
                buffer.add(value.len()),
                b' ',
                capacity as usize - value.len(),
            );
        }
    }
    0
}

/// Copy a result field as UTF-8, with space padding and no NUL terminator.
/// Table, row and column indices are zero based. NULL and absent values leave
/// the buffer unchanged; insufficient capacity reports the required byte count.
///
/// # Safety
/// `length` must be writable and aligned. `buffer` must point to `capacity`
/// writable bytes (may be null for zero capacity). Output regions must not overlap.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_result_field(
    table: u32,
    row: u32,
    column: u32,
    buffer: *mut u8,
    capacity: u32,
    length: *mut u32,
) -> u32 {
    RESULT.with(|last| {
        let result = last.borrow();
        let value = result
            .as_ref()
            .and_then(|r| r.tables.get(table as usize))
            .and_then(|t| t.rows.get(row as usize))
            .and_then(|r| r.get(column as usize))
            .map(|value| value.as_deref());
        unsafe { copy_value(value, buffer, capacity, length) }
    })
}

/// Decode an explicitly hexadecimal result field into exact bytes, without
/// padding or a terminator. Status 5 means malformed hexadecimal; statuses 0..4
/// match the text ABI. A failed decode never partially changes the destination.
/// The result is cached per thread; this function never reexecutes a command.
///
/// # Safety
/// Same pointer requirements as `l400_result_field`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_result_hex_field(
    table: u32,
    row: u32,
    column: u32,
    buffer: *mut u8,
    capacity: u32,
    length: *mut u32,
) -> u32 {
    if length.is_null() || (capacity != 0 && buffer.is_null()) {
        return 4;
    }
    unsafe { length.write(0) };
    RESULT.with(|last| {
        let result = last.borrow();
        let Some(value) = result
            .as_ref()
            .and_then(|r| r.tables.get(table as usize))
            .and_then(|t| t.rows.get(row as usize))
            .and_then(|r| r.get(column as usize))
        else {
            return 2;
        };
        let Some(value) = value.as_ref() else {
            return 1;
        };
        if value.len() % 2 != 0 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return 5;
        }
        let Ok(required) = u32::try_from(value.len() / 2) else {
            return 4;
        };
        unsafe { length.write(required) };
        if required > capacity {
            return 3;
        }
        let nibble = |byte: u8| match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            b'A'..=b'F' => byte - b'A' + 10,
            _ => unreachable!("hexadecimal was validated before copying"),
        };
        for (index, pair) in value.as_bytes().as_chunks::<2>().0.iter().enumerate() {
            unsafe {
                buffer
                    .add(index)
                    .write((nibble(pair[0]) << 4) | nibble(pair[1]))
            };
        }
        0
    })
}

/// Copy a result field as a NUL-terminated UTF-8 C string, without space padding.
/// Status codes match `l400_result_field`; length excludes the terminator.
/// Insufficient capacity includes the required terminator and never truncates.
///
/// # Safety
/// `length` must be writable/aligned, `buffer` must hold `capacity` bytes.
/// Nonzero capacity requires a nonnull buffer; output regions must not overlap.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_result_cstring(
    table: u32,
    row: u32,
    column: u32,
    buffer: *mut u8,
    capacity: u32,
    length: *mut u32,
) -> u32 {
    if length.is_null() || (capacity != 0 && buffer.is_null()) {
        return 4;
    }
    unsafe {
        length.write(0);
    }
    RESULT.with(|last| {
        let last = last.borrow();
        let Some(value) = last
            .as_ref()
            .and_then(|r| r.tables.get(table as usize))
            .and_then(|t| t.rows.get(row as usize))
            .and_then(|r| r.get(column as usize))
        else {
            return 2;
        };
        let Some(value) = value.as_ref() else {
            return 1;
        };
        if value.as_bytes().contains(&0) {
            return 4;
        }
        let Ok(required) = u32::try_from(value.len()) else {
            return 4;
        };
        unsafe {
            length.write(required);
        }
        if required >= capacity {
            return 3;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(value.as_ptr(), buffer, value.len());
            buffer.add(value.len()).write(0);
        }
        0
    })
}

/// Copy the service's UID:PROFILE for the last successful response. A native
/// child may run under a different OS account, especially for QSECOFR.
/// This identifies an application receipt. It cannot be used to assume a UID.
///
/// # Safety
/// Same pointer requirements as `l400_result_field`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_result_actor(
    buffer: *mut u8,
    capacity: u32,
    length: *mut u32,
) -> u32 {
    RESULT.with(|last| {
        let actor = last
            .borrow()
            .as_ref()
            .filter(|r| r.code == "CPF0000")
            .and_then(|r| r.session.as_ref())
            .map(|s| format!("{}:{}", s.uid, s.profile));
        unsafe { copy_value(actor.as_deref().map(Some), buffer, capacity, length) }
    })
}

/// Copy the last command message with the same buffer rules as result fields.
///
/// # Safety
/// Same pointer requirements as `l400_result_field`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_result_message(
    buffer: *mut u8,
    capacity: u32,
    length: *mut u32,
) -> u32 {
    RESULT.with(|last| {
        let result = last.borrow();
        unsafe {
            copy_value(
                result.as_ref().map(|r| Some(r.message.as_str())),
                buffer,
                capacity,
                length,
            )
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::ResultTable;

    #[test]
    fn last_actor_uses_the_returned_job_and_never_reuses_a_stale_identity() {
        let mut bytes = [0xa5; 16];
        let mut length = 0;
        store(Response {
            version: crate::service::PROTOCOL_VERSION,
            code: "CPF0000".into(),
            message: String::new(),
            session: Some(crate::service::SessionInfo {
                job_id: "synthetic".into(),
                profile: "ALICE".into(),
                uid: 1201,
                current_library: "QGPL".into(),
                library_list: vec![],
            }),
            tables: vec![],
        });
        unsafe {
            assert_eq!(l400_result_actor(bytes.as_mut_ptr(), 9, &mut length), 3);
            assert_eq!(length, 10);
            assert_eq!(bytes, [0xa5; 16]);
            assert_eq!(l400_result_actor(bytes.as_mut_ptr(), 16, &mut length), 0);
            assert_eq!(&bytes, b"1201:ALICE      ");
            store_error("transport unavailable".into());
            assert_eq!(l400_result_actor(bytes.as_mut_ptr(), 16, &mut length), 2);
            assert_eq!(length, 0);
        }
    }

    fn hex_result(value: Option<String>) {
        store(Response {
            version: 1,
            code: "CPF0000".into(),
            message: String::new(),
            session: None,
            tables: vec![ResultTable {
                columns: vec!["DATA_HEX".into()],
                rows: vec![vec![value]],
            }],
        });
    }

    #[test]
    fn hex_preserves_all_bytes_and_trailing_destination_without_cpf_change() {
        let data: Vec<u8> = (0..=255).collect();
        let encoded: String = data
            .iter()
            .enumerate()
            .map(|(i, b)| {
                if i % 2 == 0 {
                    format!("{b:02x}")
                } else {
                    format!("{b:02X}")
                }
            })
            .collect();
        hex_result(Some(encoded));
        crate::ffi::set_last_cpf("CPF3202");
        let mut buffer = [0xa5; 260];
        let mut length = 99;
        for _ in 0..2 {
            assert_eq!(
                unsafe { l400_result_hex_field(0, 0, 0, buffer.as_mut_ptr(), 260, &mut length) },
                0
            );
            assert_eq!(length, 256);
            assert_eq!(&buffer[..256], data);
            assert_eq!(&buffer[256..], [0xa5; 4]);
        }
        assert_eq!(crate::ffi::l400_last_cpf_code(), 3202);
        crate::ffi::clear_last_cpf();
    }

    #[test]
    fn hex_size_query_and_small_buffer_leave_complete_destination_unchanged() {
        hex_result(Some("00ff0180".into()));
        let mut buffer = [0xa5; 8];
        let mut length = 99;
        assert_eq!(
            unsafe { l400_result_hex_field(0, 0, 0, std::ptr::null_mut(), 0, &mut length) },
            3
        );
        assert_eq!(length, 4);
        assert_eq!(
            unsafe { l400_result_hex_field(0, 0, 0, buffer.as_mut_ptr(), 3, &mut length) },
            3
        );
        assert_eq!(length, 4);
        assert_eq!(buffer, [0xa5; 8]);
        assert_eq!(
            unsafe { l400_result_hex_field(0, 0, 0, buffer.as_mut_ptr(), 4, &mut length) },
            0
        );
        assert_eq!(buffer, [0, 255, 1, 128, 0xa5, 0xa5, 0xa5, 0xa5]);
    }

    #[test]
    fn hex_invalid_encoding_never_writes_even_a_valid_prefix() {
        for value in [
            "0", "00ff0", "00fg", "0x00", "00 ff", " 00", "00\n", "00\0", "éé", "00🦀",
        ] {
            hex_result(Some(value.into()));
            let mut buffer = [0xa5; 16];
            let mut length = 99;
            assert_eq!(
                unsafe { l400_result_hex_field(0, 0, 0, buffer.as_mut_ptr(), 16, &mut length) },
                5,
                "{value:?}"
            );
            assert_eq!(length, 0);
            assert_eq!(buffer, [0xa5; 16]);
        }
    }

    #[test]
    fn hex_empty_null_absent_and_invalid_buffers_are_distinct() {
        let mut buffer = [0xa5; 4];
        let mut length = 99;
        hex_result(Some(String::new()));
        assert_eq!(
            unsafe { l400_result_hex_field(0, 0, 0, std::ptr::null_mut(), 0, &mut length) },
            0
        );
        assert_eq!(length, 0);
        assert_eq!(
            unsafe { l400_result_hex_field(0, 0, 0, buffer.as_mut_ptr(), 4, &mut length) },
            0
        );
        assert_eq!(buffer, [0xa5; 4]);
        hex_result(None);
        assert_eq!(
            unsafe { l400_result_hex_field(0, 0, 0, buffer.as_mut_ptr(), 4, &mut length) },
            1
        );
        assert_eq!(
            unsafe { l400_result_hex_field(0, 1, 0, buffer.as_mut_ptr(), 4, &mut length) },
            2
        );
        length = 99;
        assert_eq!(
            unsafe { l400_result_hex_field(0, 0, 0, std::ptr::null_mut(), 4, &mut length) },
            4
        );
        assert_eq!(length, 99);
        assert_eq!(
            unsafe { l400_result_hex_field(0, 0, 0, buffer.as_mut_ptr(), 4, std::ptr::null_mut()) },
            4
        );
        assert_eq!(buffer, [0xa5; 4]);
    }

    #[test]
    fn hex_cached_results_are_thread_local_and_error_removes_stale_rows() {
        hex_result(Some("00ff".into()));
        std::thread::spawn(|| {
            let mut buffer = [0xa5; 2];
            let mut length = 9;
            assert_eq!(
                unsafe { l400_result_hex_field(0, 0, 0, buffer.as_mut_ptr(), 2, &mut length) },
                2
            );
            hex_result(Some("abcd".into()));
        })
        .join()
        .unwrap();
        let mut buffer = [0xa5; 2];
        let mut length = 9;
        assert_eq!(
            unsafe { l400_result_hex_field(0, 0, 0, buffer.as_mut_ptr(), 2, &mut length) },
            0
        );
        assert_eq!(buffer, [0, 255]);
        store_error("denied".into());
        assert_eq!(
            unsafe { l400_result_hex_field(0, 0, 0, buffer.as_mut_ptr(), 2, &mut length) },
            2
        );
        assert_eq!(length, 0);
        assert_eq!(buffer, [0, 255]);
    }

    #[test]
    fn hex_decodes_a_complete_maximum_keyed_payload_without_padding() {
        hex_result(Some("a5".repeat(64512)));
        let mut buffer = vec![0xff; 64513];
        let mut length = 0;
        assert_eq!(
            unsafe { l400_result_hex_field(0, 0, 0, buffer.as_mut_ptr(), 64512, &mut length) },
            0
        );
        assert_eq!(length, 64512);
        assert!(buffer[..64512].iter().all(|b| *b == 0xa5));
        assert_eq!(buffer[64512], 0xff);
    }

    #[test]
    fn declaration_contract_v07_cached_capacity_keeps_cpf_and_bytes() {
        store(Response {
            version: 1,
            code: "CPF0000".into(),
            message: String::new(),
            session: None,
            tables: vec![ResultTable {
                columns: vec!["VALUE".into()],
                rows: vec![vec![Some("existing value".into())]],
            }],
        });
        crate::ffi::set_last_cpf("CPF2204");
        let mut buffer = [b'?'; 16];
        let mut length = 0;
        for _ in 0..2 {
            assert_eq!(
                unsafe { l400_result_field(0, 0, 0, buffer.as_mut_ptr(), 3, &mut length) },
                3
            );
            assert_eq!(length, 14);
            assert_eq!(buffer, [b'?'; 16]);
            assert_eq!(crate::ffi::l400_last_cpf_code(), 2204);
        }
        // These accessors read the injected thread-local response; no runtime exists.
        crate::ffi::clear_last_cpf();
    }

    #[test]
    fn declaration_contract_v08_null_absent_and_empty_are_distinct() {
        store(Response {
            version: 1,
            code: "CPF0000".into(),
            message: String::new(),
            session: None,
            tables: vec![ResultTable {
                columns: vec!["NULL".into(), "EMPTY".into()],
                rows: vec![vec![None, Some(String::new())]],
            }],
        });
        crate::ffi::set_last_cpf("CPF2204");
        let mut buffer = [b'?'; 4];
        let mut length = 99;
        for (column, status, expected) in [(0, 1, [b'?'; 4]), (2, 2, [b'?'; 4]), (1, 0, [b' '; 4])]
        {
            buffer.fill(b'?');
            assert_eq!(
                unsafe { l400_result_field(0, 0, column, buffer.as_mut_ptr(), 4, &mut length) },
                status
            );
            assert_eq!(length, 0);
            assert_eq!(buffer, expected);
            assert_eq!(crate::ffi::l400_last_cpf_code(), 2204);
        }
        crate::ffi::clear_last_cpf();
    }

    #[test]
    fn fields_preserve_exact_text_null_empty_and_buffer_boundaries() {
        store(Response {
            version: 1,
            code: "CPF0000".into(),
            message: "result".into(),
            session: None,
            tables: vec![ResultTable {
                columns: vec![
                    "amount".into(),
                    "null".into(),
                    "empty".into(),
                    "text".into(),
                ],
                rows: vec![vec![
                    Some("99999999999999999999.99".into()),
                    None,
                    Some("".into()),
                    Some("á\t\n".into()),
                ]],
            }],
        });
        let mut buffer = [b'?'; 32];
        let mut length = 99;
        unsafe {
            assert_eq!(
                l400_result_field(0, 0, 0, buffer.as_mut_ptr(), 3, &mut length),
                3
            );
            assert_eq!(length, 23);
            assert_eq!(buffer, [b'?'; 32]);
            assert_eq!(
                l400_result_field(0, 0, 0, buffer.as_mut_ptr(), 32, &mut length),
                0
            );
            assert_eq!(&buffer[..length as usize], b"99999999999999999999.99");
            assert!(buffer[length as usize..].iter().all(|b| *b == b' '));
            let before = buffer;
            assert_eq!(
                l400_result_field(0, 0, 1, buffer.as_mut_ptr(), 32, &mut length),
                1
            );
            assert_eq!(length, 0);
            assert_eq!(buffer, before);
            assert_eq!(
                l400_result_field(0, 0, 2, buffer.as_mut_ptr(), 32, &mut length),
                0
            );
            assert_eq!(length, 0);
            assert_eq!(buffer, [b' '; 32]);
            assert_eq!(
                l400_result_field(0, 0, 3, buffer.as_mut_ptr(), 32, &mut length),
                0
            );
            assert_eq!(&buffer[..length as usize], "á\t\n".as_bytes());
            assert_eq!(
                l400_result_field(0, 0, 3, std::ptr::null_mut(), 0, &mut length),
                3
            );
            assert_eq!(length, 4);
            assert_eq!(
                l400_result_field(0, 1, 0, buffer.as_mut_ptr(), 32, &mut length),
                2
            );
            assert_eq!(
                l400_result_field(0, 0, 0, std::ptr::null_mut(), 32, &mut length),
                4
            );
            assert_eq!(
                l400_result_message(buffer.as_mut_ptr(), 32, std::ptr::null_mut()),
                4
            );
        }
    }

    #[test]
    fn results_are_thread_local_and_error_replaces_stale_rows() {
        store_error("parent".into());
        std::thread::spawn(|| {
            let mut length = 1;
            assert_eq!(
                unsafe { l400_result_message(std::ptr::null_mut(), 0, &mut length) },
                2
            );
            store_error("child".into());
        })
        .join()
        .unwrap();
        let mut buffer = [0; 16];
        let mut length = 0;
        crate::ffi::set_last_cpf("CPF2204");
        unsafe {
            assert_eq!(l400_result_message(buffer.as_mut_ptr(), 16, &mut length), 0);
            assert_eq!(&buffer[..length as usize], b"parent");
            assert_eq!(
                l400_result_field(0, 0, 0, buffer.as_mut_ptr(), 16, &mut length),
                2
            );
        }
        assert_eq!(crate::ffi::l400_last_cpf_code(), 2204);
        crate::ffi::clear_last_cpf();
    }
    #[test]
    fn cstring_returns_complete_utf8_and_nul_without_padding_or_cpf_change() {
        store(Response {
            version: 1,
            code: "CPF0000".into(),
            message: String::new(),
            session: None,
            tables: vec![crate::service::ResultTable {
                columns: vec!["REPLY".into()],
                rows: vec![vec![Some("D'Angelo ✓".into())]],
            }],
        });
        let mut buffer = [b'?'; 32];
        let mut length = 0;
        crate::ffi::set_last_cpf("CPF3202");
        assert_eq!(
            unsafe { l400_result_cstring(0, 0, 0, buffer.as_mut_ptr(), 32, &mut length) },
            0
        );
        assert_eq!(&buffer[..length as usize], "D'Angelo ✓".as_bytes());
        assert_eq!(buffer[length as usize], 0);
        assert_eq!(buffer[length as usize + 1], b'?');
        assert_eq!(crate::ffi::l400_last_cpf_code(), 3202);
    }
    #[test]
    fn cstring_capacity_counts_terminator_and_never_returns_partial_bytes() {
        store(Response {
            version: 1,
            code: "CPF0000".into(),
            message: String::new(),
            session: None,
            tables: vec![crate::service::ResultTable {
                columns: vec!["REPLY".into()],
                rows: vec![vec![Some("✓".into())]],
            }],
        });
        let mut buffer = [b'?'; 4];
        let mut length = 0;
        assert_eq!(
            unsafe { l400_result_cstring(0, 0, 0, buffer.as_mut_ptr(), 3, &mut length) },
            3
        );
        assert_eq!(length, 3);
        assert_eq!(buffer, [b'?'; 4]);
        assert_eq!(
            unsafe { l400_result_cstring(0, 0, 0, buffer.as_mut_ptr(), 4, &mut length) },
            0
        );
        assert_eq!(&buffer, "✓\0".as_bytes());
        assert_eq!(
            unsafe { l400_result_cstring(0, 0, 0, std::ptr::null_mut(), 0, &mut length) },
            3
        );
        assert_eq!(length, 3);
    }
    #[test]
    fn cstring_null_absent_and_invalid_buffers_remain_distinct() {
        store(Response {
            version: 1,
            code: "CPF0000".into(),
            message: String::new(),
            session: None,
            tables: vec![crate::service::ResultTable {
                columns: vec!["REPLY".into()],
                rows: vec![vec![None]],
            }],
        });
        let mut buffer = [b'?'; 4];
        let mut length = 9;
        assert_eq!(
            unsafe { l400_result_cstring(0, 0, 0, buffer.as_mut_ptr(), 4, &mut length) },
            1
        );
        assert_eq!(length, 0);
        assert_eq!(
            unsafe { l400_result_cstring(0, 1, 0, buffer.as_mut_ptr(), 4, &mut length) },
            2
        );
        assert_eq!(
            unsafe { l400_result_cstring(0, 0, 0, std::ptr::null_mut(), 4, &mut length) },
            4
        );
        assert_eq!(
            unsafe { l400_result_cstring(0, 0, 0, buffer.as_mut_ptr(), 4, std::ptr::null_mut()) },
            4
        );
        assert_eq!(buffer, [b'?'; 4]);
    }

    #[test]
    fn cstring_empty_requires_a_terminator_and_embedded_nul_is_rejected() {
        store(Response {
            version: 1,
            code: "CPF0000".into(),
            message: String::new(),
            session: None,
            tables: vec![crate::service::ResultTable {
                columns: vec!["EMPTY".into(), "BINARY".into()],
                rows: vec![vec![Some(String::new()), Some("a\0b".into())]],
            }],
        });
        let mut buffer = [b'?'; 8];
        let mut length = 9;
        assert_eq!(
            unsafe { l400_result_cstring(0, 0, 0, std::ptr::null_mut(), 0, &mut length) },
            3
        );
        assert_eq!(length, 0);
        assert_eq!(
            unsafe { l400_result_cstring(0, 0, 0, buffer.as_mut_ptr(), 1, &mut length) },
            0
        );
        assert_eq!(buffer[0], 0);
        buffer.fill(b'?');
        assert_eq!(
            unsafe { l400_result_cstring(0, 0, 1, buffer.as_mut_ptr(), 8, &mut length) },
            4
        );
        assert_eq!(length, 0);
        assert_eq!(buffer, [b'?'; 8]);
    }
}
