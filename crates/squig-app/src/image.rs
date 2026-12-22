// SPDX-License-Identifier: GPL-3.0-or-later
//! Pictures for other programs.

use std::ffi::{CString, c_char, c_int};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

#[allow(unsafe_code)]
unsafe extern "C" {
    fn squig_write_png(svg: *const c_char, length: usize, path: *const c_char) -> c_int;
}

/// Writes an SVG picture as a PNG file.
#[allow(unsafe_code)]
pub fn write_png(svg: &str, file: &Path) -> io::Result<()> {
    let path = CString::new(file.as_os_str().as_bytes())?;
    // SAFETY: both texts stay alive during the call, and the length is that of the first one.
    let result = unsafe { squig_write_png(svg.as_ptr().cast(), svg.len(), path.as_ptr()) };
    match result {
        0 => Ok(()),
        1 => Err(io::Error::other("Qt cannot read SVG images")),
        // Qt does not say why, so the system is asked.
        _ => Err(std::fs::File::create(file)
            .err()
            .unwrap_or_else(|| io::Error::other("Qt cannot write PNG images"))),
    }
}
