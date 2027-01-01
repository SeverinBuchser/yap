// pick: asks you one question with a few answers, and responds with the one you chose.
//
//   yap plugin open pick --wait --input '{"question":"Which database?","options":["Postgres","SQLite"]}'
//
// prints {"picked":"SQLite","why":"…"} once you choose. A `detail` under the question is Markdown,
// drawn with `yap.markdown`, such as
//
//   "## Needs\n\n- [SQL](https://sqlite.org)\n\n```sh\nbrew install sqlite\n```\n\n![Schema](schema.png)"
//
// Its top bar holds a switch between the
// answers' order as given and sorted, and a Skip button that closes the Card without an answer, so
// the command prints `Closed: …`. ⌘F focuses the answers. A message `{"filter":"post"}` (from
// `--messages`, or `yap plugin send pick '{"filter":"post"}'`) shows only the answers containing it.

const byId = (id) => document.getElementById(id);
let options = [];
let order = "given";
let filter = "";

/** Draws the answers, each a button that responds with it. */
function draw() {
  const shown = order === "sorted" ? [...options].sort((a, b) => a.localeCompare(b)) : options;
  byId("options").replaceChildren(...shown.map((option) => {
    const button = Object.assign(document.createElement("button"), { textContent: option });
    button.onclick = () => yap.respond({ picked: option, why: document.querySelector("textarea").value });
    const item = document.createElement("li");
    item.classList.toggle("hidden", !option.toLowerCase().includes(filter));
    item.append(button);
    return item;
  }));
  /** @type {Yap.HeadItem[]} (see yap.d.ts) */
  const head = [
    { kind: "switch", id: "order", value: order, options: [{ value: "given", label: "As given" }, { value: "sorted", label: "A–Z" }] },
  ];
  if (filter) head.push({ kind: "filter", id: "filter", label: `“${filter}”`, clear: "Show every answer" });
  head.push(
    { kind: "spacer" },
    { kind: "note", label: `${options.length} answers` },
    { kind: "button", id: "skip", label: "Skip", title: "Close without an answer" },
  );
  yap.setHead(head);
}

yap.register({
  /** The input the command gave: `{ question, detail?: Markdown, options: [string] }`, or null from the Search. */
  open(input) {
    byId("question").textContent = input?.question ?? "Nothing to pick";
    byId("detail").innerHTML = yap.markdown(input ? (input.detail ?? "") : "Open me with `yap plugin open pick --input …`");
    options = (input?.options ?? []).map(String);
    yap.setTitle(input?.question ? `Pick: ${input.question}` : "pick");
    draw();
  },
  receive(message) {
    if (typeof message?.filter === "string") {
      filter = message.filter.toLowerCase();
      draw();
    }
  },
  find() {
    /** @type {HTMLButtonElement | null} */ (document.querySelector("li:not(.hidden) > button"))?.focus();
  },
  head(id, value) {
    if (id === "order") order = value;
    if (id === "filter") filter = "";
    if (id === "skip") return yap.close();
    draw();
  },
});
