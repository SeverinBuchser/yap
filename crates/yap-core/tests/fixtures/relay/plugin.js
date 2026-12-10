// The Frontend of a Plugin with a Backend, for the tests: it shows what its Backend sends, and sends
// its Backend what it received.
yap.register({
  open() {},
  receive(message) {
    document.getElementById("last").textContent = JSON.stringify(message);
    yap.send(message);
  },
});
