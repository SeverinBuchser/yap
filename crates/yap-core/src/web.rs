//! Opening a link to the web in the user's browser.

use std::ffi::OsString;

/// The longest link yap opens, in bytes: longer than any real one, and well under what a command's
/// arguments may take.
const MAX_LINK: usize = 16 * 1024;

/// Why a link isn't opened.
#[derive(Debug, thiserror::Error)]
pub enum WebLinkError {
    /// Links come from files and from what Programs print, so only the web's are opened: any other
    /// scheme could start an app, or open a file.
    #[error("yap opens only http and https links")]
    NotWeb,
    /// It's longer than `MAX_LINK`.
    #[error("this link is too long to open ({0} bytes)")]
    TooLong(usize),
}

/// The command that opens `link` in the default browser: `open` on macOS, `xdg-open` on Linux.
pub fn browser_command(link: &str) -> Result<[OsString; 2], WebLinkError> {
    if link.len() > MAX_LINK {
        return Err(WebLinkError::TooLong(link.len()));
    }
    let host = link
        .split_once("://")
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
        .map(|(_, rest)| rest);
    if host.is_none_or(|rest| rest.is_empty() || rest.starts_with('/'))
        || link.contains(|c: char| c.is_whitespace() || c.is_control())
    {
        return Err(WebLinkError::NotWeb);
    }
    let opener = if cfg!(target_os = "macos") { "/usr/bin/open" } else { "xdg-open" };
    Ok([opener.into(), link.into()])
}
