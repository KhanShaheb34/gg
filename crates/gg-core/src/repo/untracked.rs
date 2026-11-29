//! An untracked file, found on the disk for the diff view without ever leaving its worktree:
//! no link on the way is followed, the last name included, and nothing is checked by its path
//! and then opened by it again (another process could put a link there in between).
//!
//! - Unix: each folder is opened from the one before it (`openat` with `O_NOFOLLOW` and
//!   `O_DIRECTORY`, starting at the worktree's own folder), and the file from the last of them
//!   with `O_NOFOLLOW` (and `O_NONBLOCK`: one swapped for a pipe does not wait for a writer);
//!   on Linux the folders with `O_PATH`, so one that may only be searched still leads on.
//!   A folder that is a link is refused, as git never lists a file under one; a file that is a
//!   link is read as one (its target, as git has it); one that became a link meanwhile too.
//! - Windows: the file is opened without following its last name if that is a link or a
//!   junction (`FILE_FLAG_OPEN_REPARSE_POINT`); then where the open handle really is (every
//!   folder resolved, `GetFinalPathNameByHandleW`) must be inside the worktree and the path its
//!   names make (no folder on the way a junction or a link) before a byte is read. What a link holds is read by its name after that check (its target's text, never
//!   what it points to).

use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::path::Path;

/// What is at a path inside the worktree.
pub(super) enum Found {
    /// Nothing (or something that is not a folder on the way).
    Missing,
    /// A symbolic link (or, on Windows, a junction): its target, never followed.
    Link(OsString),
    /// A folder (a repository inside this one, not added).
    Folder,
    /// A pipe, a socket, a device: nothing gg reads.
    Special,
    /// A file, open, and its size in bytes.
    File(File, u64),
}

/// Why it was not found.
pub(super) enum Refused {
    /// Its way leads out of the worktree (a folder on the way is a link, or the file is not
    /// where its name says).
    Outside,
    Io(io::Error),
}

/// `names` (each a name of the path, in order) under `root` (the worktree's folder, resolved).
#[cfg(unix)]
pub(super) fn open_inside(root: &Path, names: &[OsString]) -> Result<Found, Refused> {
    use sys::Kind;
    let Some((last, folders)) = names.split_last() else {
        return Err(Refused::Outside);
    };
    let mut dir = sys::open_folder(root).map_err(Refused::Io)?;
    for name in folders {
        match sys::kind_at(&dir, name) {
            Ok(Kind::Folder) => {}
            Ok(Kind::Link) => return Err(Refused::Outside),
            Ok(_) => return Ok(Found::Missing),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Found::Missing),
            Err(e) => return Err(Refused::Io(e)),
        }
        dir = match sys::open_at(
            &dir,
            name,
            libc::O_DIRECTORY | libc::O_NOFOLLOW | sys::TRAVERSE,
        ) {
            Ok(d) => d,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Found::Missing),
            // Made a link (or a file) since it was looked at: never followed.
            Err(e) if matches!(e.raw_os_error(), Some(libc::ELOOP | libc::ENOTDIR)) => {
                return Err(Refused::Outside);
            }
            Err(e) => return Err(Refused::Io(e)),
        };
    }
    let link = |dir: &File| match sys::read_link_at(dir, last) {
        Ok(target) => Ok(Found::Link(target)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Found::Missing),
        Err(e) => Err(Refused::Io(e)),
    };
    match sys::kind_at(&dir, last) {
        Ok(Kind::Link) => link(&dir),
        Ok(Kind::Folder) => Ok(Found::Folder),
        Ok(Kind::Other) => Ok(Found::Special),
        Ok(Kind::File) => {
            let flags = libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY;
            match sys::open_at(&dir, last, flags) {
                Ok(file) => opened(file),
                // Made a link since it was looked at: read as one.
                Err(e) if e.raw_os_error() == Some(libc::ELOOP) => link(&dir),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Found::Missing),
                Err(e) => Err(Refused::Io(e)),
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Found::Missing),
        Err(e) => Err(Refused::Io(e)),
    }
}

/// `names` (each a name of the path, in order) under `root` (the worktree's folder, resolved).
#[cfg(windows)]
pub(super) fn open_inside(root: &Path, names: &[OsString]) -> Result<Found, Refused> {
    use std::os::windows::fs::{MetadataExt as _, OpenOptionsExt as _};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    };
    if names.is_empty() {
        return Err(Refused::Outside);
    }
    let path = names.iter().fold(root.to_path_buf(), |p, n| p.join(n));
    let file = match std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(&path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Found::Missing),
        // ERROR_DIRECTORY: a name on the way is a file, not a folder.
        Err(e) if e.raw_os_error() == Some(267) => return Ok(Found::Missing),
        Err(e) => return Err(Refused::Io(e)),
    };
    // Where the open handle really is, each folder on the way resolved: inside, and where its
    // names say (no folder on the way a junction or a link, even one that stays inside, as on
    // Unix), or never read.
    let real = sys::final_path(&file).map_err(Refused::Io)?;
    let lower = |p: &Path| p.to_string_lossy().to_lowercase();
    if !real.starts_with(root) || lower(&real) != lower(&path) {
        return Err(Refused::Outside);
    }
    let meta = file.metadata().map_err(Refused::Io)?;
    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return match std::fs::read_link(&path) {
            Ok(target) => Ok(Found::Link(target.into_os_string())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Found::Missing),
            Err(e) => Err(Refused::Io(e)),
        };
    }
    if meta.is_dir() {
        return Ok(Found::Folder);
    }
    opened(file)
}

/// Neither Unix nor Windows: nothing is read.
#[cfg(not(any(unix, windows)))]
pub(super) fn open_inside(_root: &Path, _names: &[OsString]) -> Result<Found, Refused> {
    Err(Refused::Io(io::Error::from(io::ErrorKind::Unsupported)))
}

/// A file opened: read only when it is a regular file (checked on the open handle).
#[cfg(any(unix, windows))]
fn opened(file: File) -> Result<Found, Refused> {
    let meta = file.metadata().map_err(Refused::Io)?;
    if !meta.is_file() {
        return Ok(Found::Special);
    }
    let size = meta.len();
    Ok(Found::File(file, size))
}

#[cfg(unix)]
mod sys {
    use std::ffi::{CString, OsStr, OsString};
    use std::fs::File;
    use std::io;
    use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd};
    use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};

    /// What an entry of a folder is, its own kind (a link is not followed).
    pub(super) enum Kind {
        Link,
        Folder,
        File,
        Other,
    }

    /// Opened only to find what is under it: on Linux `O_PATH`, which needs no permission to
    /// read the folder (one that may only be searched still leads to a file in it).
    #[cfg(target_os = "linux")]
    pub(super) const TRAVERSE: libc::c_int = libc::O_PATH;
    #[cfg(not(target_os = "linux"))]
    pub(super) const TRAVERSE: libc::c_int = 0;

    /// The worktree's own folder, opened to find what is under it.
    pub(super) fn open_folder(path: &std::path::Path) -> io::Result<File> {
        use std::os::unix::fs::OpenOptionsExt as _;
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_CLOEXEC | TRAVERSE)
            .open(path)
    }

    fn c_name(name: &OsStr) -> io::Result<CString> {
        CString::new(name.as_bytes()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))
    }

    /// The kind of `name` in folder `dir`.
    pub(super) fn kind_at(dir: &File, name: &OsStr) -> io::Result<Kind> {
        let c = c_name(name)?;
        let mut st = std::mem::MaybeUninit::<libc::stat>::uninit();
        // SAFETY: `dir` is an open folder, `c` a NUL-terminated name, `st` a valid out buffer.
        let r = unsafe {
            libc::fstatat(
                dir.as_raw_fd(),
                c.as_ptr(),
                st.as_mut_ptr(),
                libc::AT_SYMLINK_NOFOLLOW,
            )
        };
        if r != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: fstatat succeeded, so it filled `st`.
        let st = unsafe { st.assume_init() };
        Ok(match st.st_mode & libc::S_IFMT {
            libc::S_IFLNK => Kind::Link,
            libc::S_IFDIR => Kind::Folder,
            libc::S_IFREG => Kind::File,
            _ => Kind::Other,
        })
    }

    /// `name` in folder `dir`, opened for reading with `flags` (and close-on-exec).
    pub(super) fn open_at(dir: &File, name: &OsStr, flags: libc::c_int) -> io::Result<File> {
        let c = c_name(name)?;
        // SAFETY: `dir` is an open folder and `c` a NUL-terminated name.
        let fd = unsafe {
            libc::openat(
                dir.as_raw_fd(),
                c.as_ptr(),
                libc::O_RDONLY | libc::O_CLOEXEC | flags,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `fd` was just opened and is owned by nothing else.
        Ok(File::from(unsafe { OwnedFd::from_raw_fd(fd) }))
    }

    /// The target of link `name` in folder `dir`.
    pub(super) fn read_link_at(dir: &File, name: &OsStr) -> io::Result<OsString> {
        let c = c_name(name)?;
        let mut buf = vec![0u8; 1024];
        loop {
            // SAFETY: `dir` is an open folder, `c` a NUL-terminated name, `buf` writable for
            // its length.
            let n = unsafe {
                libc::readlinkat(
                    dir.as_raw_fd(),
                    c.as_ptr(),
                    buf.as_mut_ptr().cast(),
                    buf.len(),
                )
            };
            let Ok(n) = usize::try_from(n) else {
                return Err(io::Error::last_os_error());
            };
            if n < buf.len() {
                buf.truncate(n);
                return Ok(OsString::from_vec(buf));
            }
            if buf.len() >= 1 << 20 {
                return Err(io::Error::other("the link's target is too long"));
            }
            buf.resize(buf.len() * 2, 0);
        }
    }
}

#[cfg(windows)]
mod sys {
    use std::ffi::OsString;
    use std::fs::File;
    use std::io;
    use std::os::windows::ffi::OsStringExt as _;
    use std::os::windows::io::AsRawHandle as _;
    use std::path::PathBuf;

    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_NAME_NORMALIZED, GetFinalPathNameByHandleW, VOLUME_NAME_DOS,
    };

    /// Where the open `file` really is: its path with every folder and link resolved, as
    /// `dunce::canonicalize` gives a path (without `\\?\` where it can).
    pub(super) fn final_path(file: &File) -> io::Result<PathBuf> {
        let handle = file.as_raw_handle() as HANDLE;
        let mut buf = vec![0u16; 512];
        loop {
            let len = u32::try_from(buf.len()).unwrap_or(u32::MAX);
            // SAFETY: the handle is open (held by `file`); `buf` is writable for `len` units.
            let n = unsafe {
                GetFinalPathNameByHandleW(
                    handle,
                    buf.as_mut_ptr(),
                    len,
                    FILE_NAME_NORMALIZED | VOLUME_NAME_DOS,
                )
            };
            let n = n as usize;
            if n == 0 {
                return Err(io::Error::last_os_error());
            }
            if n < buf.len() {
                buf.truncate(n);
                let path = PathBuf::from(OsString::from_wide(&buf));
                return Ok(dunce::simplified(&path).to_path_buf());
            }
            // Too small: `n` is the size it needs, its NUL included.
            buf.resize(n + 1, 0);
        }
    }
}
