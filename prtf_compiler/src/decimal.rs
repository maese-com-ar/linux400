use crate::RenderError;

pub(crate) fn decode(text: &str, precision: u32, scale: u32) -> Result<i128, RenderError> {
    let fail = || {
        RenderError(format!(
            "Expected canonical decimal ({precision},{scale}), without rounding"
        ))
    };
    if text.len() > 34 {
        return Err(fail());
    }
    let (negative, magnitude) = match text.strip_prefix('-') {
        Some(value) => (true, value),
        None => (false, text),
    };
    let (whole, fraction) = if scale == 0 {
        (magnitude, "")
    } else {
        magnitude.split_once('.').ok_or_else(fail)?
    };
    if whole.is_empty()
        || (whole.len() > 1 && whole.starts_with('0'))
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || fraction.len() != scale as usize
        || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(fail());
    }
    let coefficient = format!("{whole}{fraction}")
        .parse::<i128>()
        .map_err(|_| fail())?;
    if coefficient >= 10_i128.pow(precision) || (negative && coefficient == 0) {
        return Err(fail());
    }
    Ok(if negative { -coefficient } else { coefficient })
}

pub(crate) fn encode(value: i128, scale: u32) -> String {
    let magnitude = value.unsigned_abs();
    let sign = if value < 0 { "-" } else { "" };
    if scale == 0 {
        return format!("{sign}{magnitude}");
    }
    let factor = 10_u128.pow(scale);
    format!(
        "{sign}{}.{:0width$}",
        magnitude / factor,
        magnitude % factor,
        width = scale as usize
    )
}
