//! Native consumer fixture only; no Linux/400 runtime/terminal/installed API.
use l400_dspf::{DisplayError, DisplayPlan, Event, Frame, ScreenSize};
use l400_format_bindings::{
    ResponseBinding, Status,
    response::exchange::{Completion, Exchange, Input, ProgramData, Transport},
};
use std::collections::VecDeque;
const SOURCE: &str = include_str!("../tests/response_native/display.dds");
struct Driver {
    events: VecDeque<Input>,
    frames: Vec<Frame>,
    fail_present: bool,
}
impl Transport for Driver {
    fn present(&mut self, frame: &Frame, _: Option<&str>) -> Result<(), String> {
        self.frames.push(frame.clone());
        if self.fail_present {
            Err("synthetic unavailable display".into())
        } else {
            Ok(())
        }
    }
    fn read(&mut self) -> Result<Input, String> {
        Ok(self.events.pop_front().unwrap_or(Input::EndOfInput))
    }
}
/// # Safety
/// Caller owns valid, disjoint main-record and output spans plus aligned written/
/// frame counters. This TEST EXPORT is not a public job/display/runtime ABI.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fixture_dspf_exchange(
    mode: u32,
    record: *mut u8,
    record_len: u32,
    output: *mut u8,
    capacity: u32,
    written: *mut u32,
    frames: *mut u32,
) -> u32 {
    if record.is_null() || output.is_null() || written.is_null() || frames.is_null() || mode > 7 {
        return Status::InvalidArgument as u32;
    }
    let binding = ResponseBinding::compile(SOURCE, "FORM", None).unwrap();
    if capacity < (binding.max_bytes() as u32) {
        return Status::Capacity as u32;
    }
    if record_len as usize != binding.main().record_len() {
        return Status::InvalidRecord as u32;
    }
    let Ok(values) = binding
        .main()
        .decode(unsafe { std::slice::from_raw_parts(record, record_len as usize) })
    else {
        return Status::InvalidRecord as u32;
    };
    let mut data = ProgramData {
        values,
        rows: vec![],
    };
    let original = data.clone();
    let events = match mode {
        0 | 5 => vec![
            Input::Event(Event::Replace("9007199254740992.03".into())),
            Input::Event(Event::Function(17)),
        ],
        1 => vec![
            Input::Event(Event::Replace("bad".into())),
            Input::Event(Event::Function(12)),
        ],
        2 => vec![
            Input::Event(Event::Replace("2.00".into())),
            Input::EndOfInput,
        ],
        3 => vec![Input::Event(Event::Replace("2.00".into())), Input::Cancel],
        4 => vec![
            Input::Event(Event::Replace("bad".into())),
            Input::Event(Event::Function(17)),
            Input::Event(Event::Replace("3.50".into())),
            Input::Event(Event::Function(17)),
        ],
        6 => vec![Input::Event(Event::Function(3))],
        _ => vec![],
    };
    let mut driver = Driver {
        events: events.into(),
        frames: vec![],
        fail_present: mode == 7,
    };
    let x = Exchange::new(
        binding,
        DisplayPlan {
            size: ScreenSize::new(24, 80).unwrap(),
            format: "FORM".into(),
            subfile: None,
        },
        8,
    )
    .unwrap();
    let result = x.run(&mut data, &mut driver, |_| {
        if mode == 5 {
            Err(DisplayError(
                "synthetic application validator unavailable".into(),
            ))
        } else {
            Ok(vec![])
        }
    });
    unsafe {
        frames.write(driver.frames.len() as u32);
    }
    match result {
        Ok(Completion::Function { response, wire }) => {
            if mode == 4 && !driver.frames.iter().any(|f| !f.errors.is_empty()) {
                return Status::Internal as u32;
            }
            let staged = if response.data.is_some() {
                match x.binding().main().encode(&data.values) {
                    Ok(b) => Some(b),
                    Err(_) => return Status::InvalidRecord as u32,
                }
            } else {
                if data != original {
                    return Status::Internal as u32;
                }
                None
            };
            // Complete exchange/record/wire prepared before caller-owned bytes change.
            unsafe {
                if let Some(bytes) = staged {
                    std::ptr::copy_nonoverlapping(bytes.as_ptr(), record, bytes.len());
                }
                std::ptr::copy_nonoverlapping(wire.as_ptr(), output, wire.len());
                written.write(wire.len() as u32);
            }
            0
        }
        Ok(Completion::Cancelled) => {
            if data == original {
                100
            } else {
                Status::Internal as u32
            }
        }
        Ok(Completion::EndOfInput) => {
            if data == original {
                101
            } else {
                Status::Internal as u32
            }
        }
        Err(_) => {
            if data == original {
                Status::InvalidRecord as u32
            } else {
                Status::Internal as u32
            }
        }
        _ => Status::Internal as u32,
    }
}
