//! Seam A: a Reply made from what you typed in a reply bar and the references you added, as the
//! waiting command prints it.

use yap_core::{Ending, Reference, Reply};

fn lines(path: &str, lines: &str) -> Reference {
    Reference { path: Some(path.into()), lines: Some(lines.into()), ..Reference::default() }
}

/// A Reference as yap's page sends it.
fn sent(reference: serde_json::Value) -> Reference {
    serde_json::from_value(reference).unwrap()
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

#[test]
fn a_reply_prints_a_plugins_own_data_with_the_plugins_name() {
    let data = serde_json::json!({ "forge": "github", "number": 12 });
    let reference = sent(serde_json::json!({ "plugin": "issues", "data": data }));

    let output = Ending::Replied(Reply::new(Some("this one".into()), vec![reference])).output();

    assert_eq!(
        output,
        r#"{"kind":"reply","text":"this one","references":[{"plugin":"issues","data":{"forge":"github","number":12}}]}"#
    );
}

#[test]
fn a_reference_whose_data_is_larger_than_a_message_is_dropped() {
    let large = sent(serde_json::json!({ "plugin": "issues", "data": "x".repeat(1_000_000), "commit": "3f2a9c1" }));

    let reply = Reply::new(None, vec![large, lines("src/auth.rs", "12")]);

    assert_eq!(reply, Reply::Reply { text: String::new(), references: vec![lines("src/auth.rs", "12")] });
}
