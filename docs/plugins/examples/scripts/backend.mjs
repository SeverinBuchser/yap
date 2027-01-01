// The Backend of the scripts example: it reads the `scripts` of each Place's package.json, sends
// them to its Card, and runs the one you choose in a new Terminal.
//
// It talks to yap in JSON lines: it reads `{"from":…,"message":…}` on stdin, and writes
// `{"to":…,"message":…}` on stdout. Anything else it prints goes to stderr, which yap shows in the
// Card if the Backend fails.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { createInterface } from "node:readline";

/** The Workspace's Places, as yap's `workspace` line gives them. */
let places = [];

/** What runs a script: the `runner` setting, which yap's `settings` line gives. */
let runner = "npm";

/** Writes one line to yap. */
const say = (to, message) => process.stdout.write(JSON.stringify({ to, message }) + "\n");

/** A string as one word of a shell's command line. */
const quote = (text) => `'${text.replaceAll("'", `'\\''`)}'`;

/** `{ name: command }` from the package.json in `root`, or `{}` when it has none. */
function scriptsIn(root) {
  try {
    return JSON.parse(readFileSync(join(root, "package.json"), "utf8")).scripts ?? {};
  } catch {
    return {};
  }
}

/** Sends the Card each Place that has scripts. */
function list() {
  const withScripts = places
    .map((place) => ({
      root: place.root,
      name: place.name,
      scripts: Object.entries(scriptsIn(place.root)).map(([name, command]) => ({ name, command })),
    }))
    .filter((place) => place.scripts.length > 0);
  say("card", { places: withScripts });
}

/** Runs `script` of the Place at `root` in a new Terminal, if the Place has it. */
function run({ root, script }) {
  if (!places.some((place) => place.root === root) || !(script in scriptsIn(root))) return;
  say("terminal", `cd ${quote(root)} && ${runner} run ${quote(script)}`);
  // Heard only when `yap plugin open scripts --wait --messages` waits on the Card.
  say("command", { ran: script, root });
}

for await (const line of createInterface({ input: process.stdin })) {
  const { from, message } = JSON.parse(line);
  if (from === "workspace") {
    places = message.places;
    list();
  } else if (from === "settings") {
    ({ runner } = message);
  } else if ((from === "card" || from === "command") && message === "refresh") {
    list();
  } else if (from === "card" && message?.run) {
    run(message.run);
  } else if (from === "closed") {
    break;
  }
}
