// A small Plugin that exercises the whole interface: it shows its input and what it receives,
// sends what you type, responds with it, and answers find().
const log = (text) => {
  const line = document.createElement("div");
  line.textContent = text;
  document.getElementById("log").append(line);
};
const field = document.getElementById("text");

yap.register({
  open(input) {
    document.getElementById("input").textContent = `open(${JSON.stringify(input)})`;
    yap.setTitle(input?.title ?? "echo");
    yap.send({ opened: input, focused: document.activeElement === field });
    field.focus();
  },
  receive(message) {
    log(`receive(${JSON.stringify(message)})`);
    yap.send({ echo: message });
    // A command can end the Card by asking: {"respond": …}.
    if (message && "respond" in message) yap.respond(message.respond);
  },
  find() {
    log("find()");
    field.focus();
  },
});
document.getElementById("send").onclick = () => yap.send({ typed: field.value });
document.getElementById("respond").onclick = () => yap.respond({ typed: field.value });
