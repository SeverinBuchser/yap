// The Frontend of the scripts example: the package.json scripts of the Workspace's Places, each with a Run
// button. Its Backend (backend.mjs) reads them, and runs one in a new Terminal when the Frontend
// sends `{ run: { root, script } }`. A Workspace of several Places gets a menu in the top bar.

let places = [];
let shown = null; // the root of the Place shown
let runner = "npm"; // the `runner` setting

function draw() {
  const place = places.find((p) => p.root === shown) ?? places[0];
  shown = place?.root ?? null;
  document.getElementById("empty").textContent = place ? "" : "No package.json with scripts in this Workspace.";
  document.getElementById("rows").replaceChildren(...(place?.scripts ?? []).map((script) => {
    const row = document.createElement("tr");
    const cell = (text, cls) => Object.assign(document.createElement("td"), { textContent: text, className: cls ?? "" });
    const run = Object.assign(document.createElement("button"), { textContent: "Run", title: `${runner} run ${script.name}` });
    run.onclick = () => yap.send({ run: { root: place.root, script: script.name } });
    const act = cell("", "act");
    act.append(run);
    row.append(cell(script.name), cell(script.command, "command"), act);
    return row;
  }));
  yap.setHead([
    // A `pick` with fewer than two options is hidden, so a Workspace of one Place shows none.
    { kind: "pick", id: "place", value: shown ?? "", options: places.map((p) => ({ value: p.root, label: p.name })) },
    { kind: "spacer" },
    { kind: "button", id: "refresh", label: "Refresh", title: "Read package.json again" },
  ]);
}

yap.register({
  open() {
    yap.setTitle("Scripts");
  },
  /** The Plugin's settings, before `open` and again when you change one. */
  settings(values) {
    runner = String(values.runner);
    draw();
  },
  /** With a Backend, everything the Frontend receives is from it: here, `{ places }`. */
  receive(message) {
    if (!message?.places) return;
    places = message.places;
    draw();
  },
  head(id, value) {
    if (id === "place") {
      shown = value;
      draw();
    }
    if (id === "refresh") yap.send("refresh");
  },
});
