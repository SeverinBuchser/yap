//! Seam A: which links open in the browser.

use yap_core::{WebLinkError, browser_command};

#[test]
fn a_web_link_opens_in_the_default_browser() {
    let link = "https://example.com/a?b=c&d=%20#e";

    let command = browser_command(link).unwrap();

    let opener = if cfg!(target_os = "macos") { "/usr/bin/open" } else { "xdg-open" };
    assert_eq!(command, [opener, link]);
}

#[test]
fn a_link_that_isnt_to_the_web_isnt_opened() {
    for link in [
        "file:///etc/passwd",
        "ssh://host",
        "-a Calculator",
        "javascript:alert(1)",
        "https://",
        "http:///x",
        "https://a b",
    ] {
        assert!(matches!(browser_command(link), Err(WebLinkError::NotWeb)), "{link}");
    }
}

#[test]
fn a_link_too_long_for_a_command_isnt_opened() {
    let link = format!("https://example.com/{}", "a".repeat(20_000));

    assert!(matches!(browser_command(&link), Err(WebLinkError::TooLong(_))));
}
