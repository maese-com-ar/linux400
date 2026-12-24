//! Project the supervisor's public IPL receipt without reading private PTF data.
use std::{
    collections::BTreeSet,
    fmt::Write,
    fs::{self, OpenOptions},
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

const MAX: usize = 24 * 1024;

fn version(value: &str) -> Option<[u32; 3]> {
    let mut pieces = value.split('.');
    let mut level = [0; 3];
    for field in &mut level {
        let text = pieces.next()?;
        if text.len() > 6
            || !text.bytes().all(|c| c.is_ascii_digit())
            || text.len() > 1 && text.starts_with('0')
        {
            return None;
        }
        *field = text.parse().ok()?;
    }
    pieces.next().is_none().then_some(level)
}

fn parse(text: &str, boot: &str) -> Option<String> {
    if text.len() > MAX || !text.ends_with('\n') || !text.is_ascii() {
        return None;
    }
    let mut lines = text.split_terminator('\n');
    let ["L400PTF1", id, base, current]: [&str; 4] = lines
        .next()?
        .split(' ')
        .collect::<Vec<_>>()
        .try_into()
        .ok()?
    else {
        return None;
    };
    if id != boot || id.is_empty() {
        return None;
    }
    let mut level = version(base)?;
    let mut ids = BTreeSet::new();
    let mut body = String::new();
    for line in lines {
        let [name, previous, target, hash]: [&str; 4] =
            line.split(' ').collect::<Vec<_>>().try_into().ok()?;
        let next = version(target)?;
        if ids.len() == 128
            || name.len() > 32
            || !name.as_bytes().first()?.is_ascii_uppercase()
            || !name
                .bytes()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
            || !ids.insert(name)
            || hash.len() != 64
            || !hash
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            || version(previous)? != level
            || level[..2] != next[..2]
            || next[2] <= level[2]
        {
            return None;
        }
        writeln!(body, "\n{name}    {previous} -> {target}\nSHA-256  {hash}").ok()?;
        level = next;
    }
    if version(current)? != level {
        return None;
    }
    Some(format!(
        "Confirmed level  {current}\nBase release     {base}\nActive PTFs      {}\n{body}",
        ids.len()
    ))
}

pub(super) fn installed() -> bool {
    Path::new("/etc/l400/installed").exists()
}

pub(super) fn display() -> Option<String> {
    let dir = fs::symlink_metadata("/run/l400").ok()?;
    if !dir.is_dir() || dir.uid() != 0 || dir.mode() & 0o022 != 0 {
        return None;
    }
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open("/run/l400/ptf-level")
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.uid() != 0 || meta.nlink() != 1 || meta.mode() & 0o7777 != 0o644 {
        return None;
    }
    let mut data = String::new();
    file.take((MAX + 1) as u64).read_to_string(&mut data).ok()?;
    parse(&data, boot.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_boot_chain_is_distinct_from_staging() {
        let text = format!(
            "L400PTF1 boot 0.2.0 0.2.1\nABC1 0.2.0 0.2.1 {}\n",
            "b".repeat(64)
        );
        let result = parse(&text, "boot").unwrap();
        assert!(result.contains("Confirmed level  0.2.1"));
        assert!(result.contains("ABC1    0.2.0 -> 0.2.1"));
        assert!(parse(&text, "old").is_none());
        assert!(
            parse("L400PTF1 boot 0.2.0 0.2.0\n", "boot")
                .unwrap()
                .contains("Active PTFs      0")
        );
    }

    #[test]
    fn no_disclosure_from_unconfirmed_or_corrupt_receipts() {
        let hash = "e".repeat(64);
        for value in [
            "L400PTF1 boot 0.2.0 0.2.1\n".to_owned(),
            format!("L400PTF1 boot 0.2.0 0.2.1\nX 0.1.0 0.2.1 {hash}\n"),
            format!("L400PTF1 boot 0.2.0 0.3.1\nX 0.2.0 0.3.1 {hash}\n"),
            format!("L400PTF1 boot 0.2.0 0.2.1\nX\x1b 0.2.0 0.2.1 {hash}\n"),
            format!("L400PTF1 boot 0.2.0 0.2.2\nX 0.2.0 0.2.1 {hash}\nX 0.2.1 0.2.2 {hash}\n"),
            "L400PTF1 boot 0.2.0 0.2.1\nX 0.2.0 0.2.1 XX\n".to_owned(),
        ] {
            assert!(parse(&value, "boot").is_none());
        }
    }
}
