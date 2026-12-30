//! Capacity of the disk a path lives on.

use serde::Serialize;
use std::io;
use std::path::Path;

/// Size and space available to the user, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DiskSpace {
    pub total: u64,
    pub free: u64,
}

/// Total and free space of the volume that holds `path`.
#[cfg(unix)]
pub fn space(path: &Path) -> io::Result<DiskSpace> {
    let s = rustix::fs::statvfs(path)?;
    Ok(DiskSpace {
        total: s.f_blocks.saturating_mul(s.f_frsize),
        free: s.f_bavail.saturating_mul(s.f_frsize),
    })
}

/// Total and free space of the volume that holds `path`.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn space(path: &Path) -> io::Result<DiskSpace> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let (mut free, mut total) = (0u64, 0u64);
    // SAFETY: `wide` is NUL-terminated and both out pointers are valid for the call.
    let ok =
        unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(DiskSpace { total, free })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_volume_of_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let s = space(dir.path()).unwrap();
        assert!(s.total > 0);
        assert!(s.free <= s.total);
    }

    #[test]
    fn missing_path_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(space(&dir.path().join("missing").join("deeper")).is_err());
    }
}
