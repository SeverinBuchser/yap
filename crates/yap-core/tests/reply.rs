//! Seam A: a Reply made from what you typed in a reply bar and the references you added.

use yap_core::{Reference, Reply};

fn lines(path: &str, lines: &str) -> Reference {
    Reference { path: Some(path.into()), lines: Some(lines.into()), quote: None, commit: None }
}

#[test]
fn a_reply_with_no_text_and_no_references_is_done() {
    let reply = Reply::new(Some("  \n".into()), Vec::new());

    assert_eq!(reply, Reply::Done);
}

#[test]
fn a_reply_carries_its_references_without_text() {
    let reply = Reply::new(None, vec![lines("src/auth.rs", "12-18")]);

    assert_eq!(reply, Reply::Reply { text: String::new(), references: vec![lines("src/auth.rs", "12-18")] });
}

#[test]
fn a_replys_text_loses_the_blanks_around_it() {
    let reply = Reply::new(Some("  retry belongs here \n".into()), Vec::new());

    assert_eq!(reply, Reply::Reply { text: "retry belongs here".into(), references: Vec::new() });
}
