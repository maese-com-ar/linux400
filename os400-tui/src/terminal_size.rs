//! Initialize a terminal that has no negotiated dimensions (notably serial).
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd};

pub fn ensure_nonzero_size(fd: BorrowedFd<'_>) -> io::Result<bool> {
    let mut size: libc::winsize = unsafe { std::mem::zeroed() };
    if unsafe { libc::ioctl(fd.as_raw_fd(), libc::TIOCGWINSZ, &mut size) } < 0 {
        return Err(io::Error::last_os_error());
    }
    if size.ws_row != 0 && size.ws_col != 0 {
        return Ok(false);
    }
    size.ws_row = 24;
    size.ws_col = 80;
    if unsafe { libc::ioctl(fd.as_raw_fd(), libc::TIOCSWINSZ, &size) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::{AsFd, FromRawFd, OwnedFd};

    #[test]
    fn actual_pty_gets_default_only_for_missing_dimensions() {
        let (mut master, mut slave) = (-1, -1);
        assert_eq!(
            unsafe {
                libc::openpty(
                    &mut master,
                    &mut slave,
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    std::ptr::null(),
                )
            },
            0
        );
        let _master = unsafe { OwnedFd::from_raw_fd(master) };
        let slave = unsafe { OwnedFd::from_raw_fd(slave) };
        for (rows, cols, expected) in [
            (0, 0, (24, 80)),
            (0, 132, (24, 80)),
            (27, 0, (24, 80)),
            (27, 132, (27, 132)),
            (20, 60, (20, 60)),
        ] {
            let mut size = libc::winsize {
                ws_row: rows,
                ws_col: cols,
                ws_xpixel: 123,
                ws_ypixel: 456,
            };
            assert_eq!(
                unsafe { libc::ioctl(slave.as_raw_fd(), libc::TIOCSWINSZ, &size) },
                0
            );
            assert_eq!(
                ensure_nonzero_size(slave.as_fd()).unwrap(),
                rows == 0 || cols == 0
            );
            assert_eq!(
                unsafe { libc::ioctl(slave.as_raw_fd(), libc::TIOCGWINSZ, &mut size) },
                0
            );
            assert_eq!((size.ws_row, size.ws_col), expected);
            assert_eq!((size.ws_xpixel, size.ws_ypixel), (123, 456));
        }
    }
}
