//! Seam A: what a Program copies through its Terminal (OSC 52).

use yap_core::copied_text;

#[test]
fn a_program_copies_text_to_the_clipboard() {
    assert_eq!(copied_text("c;Z3LDvGV6aQph").as_deref(), Some("grüezi\na"));
    assert_eq!(copied_text(";YQ==").as_deref(), Some("a"));
}

#[test]
fn a_program_cant_read_the_clipboard() {
    assert_eq!(copied_text("c;?"), None);
}

#[test]
fn what_isnt_text_for_the_clipboard_leaves_it_alone() {
    for sequence in ["p;YQ==", "c;", "c;not base64!", "c;/w==", "YQ=="] {
        assert_eq!(copied_text(sequence), None, "{sequence}");
    }
}
