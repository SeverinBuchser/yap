// A Plugin with yap's prompt bar under its Card (ADR 0016): it adds a Reference, and takes a Reply.
yap.register({ open() { yap.reference({ chip: "@note", say: "the note", reply: { quote: "the note" } }); } });
