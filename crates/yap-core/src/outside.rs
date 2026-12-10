//! Files outside the Workspace (#24, ADR 0012): a Card shows any readable file on disk. The
//! Workspace bounds what yap searches, not what you can look at. The page names such a file with an
//! empty root and its absolute path, links resolved.

use std::path::{Path, PathBuf};

use crate::place::MAX_FILE;

/// Why a file outside the Workspace can't be shown.
#[derive(Debug, thiserror::Error)]
pub enum OutsideError {
    /// The path isn't absolute: a Card names a file outside the Workspace by its full path.
    #[error("{} isn't an absolute path", .0.display())]
    NotAbsolute(PathBuf),
    /// A folder is a Workspace, not a file.
    #[error("{path} is a folder: open it as the Workspace with `yap {path}`", path = .0.display())]
    Folder(PathBuf),
    /// Nothing is there.
    #[error("there's no file at {}", .0.display())]
    Missing(PathBuf),
    /// A device, socket or pipe.
    #[error("{} isn't a file but a device, a socket or a pipe", .0.display())]
    NotAFile(PathBuf),
    /// It's a file, and yap isn't allowed to read it.
    #[error("can't read {}: {message}", path.display())]
    Read { path: PathBuf, message: String },
    /// The Workspace can't say where the file is.
    #[error(transparent)]
    Place(#[from] crate::place::PlaceError),
    /// A file that was shown isn't there any more.
    #[error("this file is gone: {} isn't there any more", .0.display())]
    Gone(PathBuf),
    /// The file is larger than yap shows.
    #[error("{} is too large to show ({size} bytes, and the limit is {MAX_FILE})", path.display())]
    TooLarge { path: PathBuf, size: u64 },
}

/// The file at the absolute `path`, with every link resolved, if a Card can show it: a file yap can read.
/// Whether it's in the Workspace is for the Workspace to say.
pub fn check_outside(path: &Path) -> Result<PathBuf, OutsideError> {
    if !path.is_absolute() {
        return Err(OutsideError::NotAbsolute(path.to_path_buf()));
    }
    let resolved = path.canonicalize().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => OutsideError::Missing(path.to_path_buf()),
        _ => OutsideError::Read { path: path.to_path_buf(), message: e.to_string() },
    })?;
    if resolved.is_dir() {
        return Err(OutsideError::Folder(path.to_path_buf()));
    }
    if !resolved.is_file() {
        return Err(OutsideError::NotAFile(path.to_path_buf()));
    }
    std::fs::File::open(&resolved)
        .map_err(|e| OutsideError::Read { path: path.to_path_buf(), message: e.to_string() })?;
    Ok(resolved)
}

/// The bytes of the file at `path`. Refuses what `check_outside` refuses, and a file larger than a
/// Card in the Workspace shows. A file that's gone says so, for a Card restored with the Layout.
pub fn read_outside(path: &Path) -> Result<Vec<u8>, OutsideError> {
    let path = check_outside(path).map_err(|e| match e {
        OutsideError::Missing(path) => OutsideError::Gone(path),
        e => e,
    })?;
    let read_error = |e: std::io::Error| OutsideError::Read { path: path.clone(), message: e.to_string() };
    let size = path.metadata().map_err(read_error)?.len();
    if size > MAX_FILE {
        return Err(OutsideError::TooLarge { path, size });
    }
    std::fs::read(&path).map_err(read_error)
}
