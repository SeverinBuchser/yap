// yap's script in a Plugin's page (ADR 0009). It runs first, in the sandboxed iframe, and makes the
// interface: a Plugin's `plugin.js` calls `yap.register({ open, receive, find, head, settings })` to say what
// yap may call, and `yap.setTitle(text)`, `yap.setHead(items)`, `yap.send(message)`,
// `yap.respond(response)`, `yap.close()`, `yap.openFile(file)` and `yap.reference(reference)` to
// reach yap (ADR 0016). Everything goes to
// yap's page as a message, which yap's page checks. `yap.highlight(text, path)` and
// `yap.markdown(text)` stay here: they're yap's own highlighter and Markdown renderer, which the core
// puts before this script as `yapHighlight` and `yapMarkdown`. It also takes away WebRTC,
// which the page's policy can't stop, and the frames that would bring it back, hands yap's ⌘
// shortcuts on, and tells yap when the Plugin's Card is used.
(() => {
  "use strict";
  const RTC = ["RTCPeerConnection", "webkitRTCPeerConnection"];
  const neuter = (win) => {
    for (const name of RTC) {
      try { Object.defineProperty(win, name, { value: undefined, configurable: false, writable: false }); } catch (_) {}
    }
  };
  neuter(window);
  // A policy can't stop a child frame of `about:blank` or `srcdoc`, which has a fresh `window` with its
  // own WebRTC. So a frame's window is taken from it as the Plugin asks for it, and frames and the like
  // are removed once they're in the page. This isn't airtight (ADR 0009): `window[0]` right after
  // inserting a frame, in the same task, is out of reach.
  for (const [proto, props] of [[HTMLIFrameElement.prototype, ["contentWindow", "contentDocument"]], [HTMLFrameElement.prototype, ["contentWindow", "contentDocument"]]]) {
    for (const prop of props) {
      const get = Object.getOwnPropertyDescriptor(proto, prop)?.get;
      if (!get) continue;
      Object.defineProperty(proto, prop, {
        configurable: false,
        get() {
          const value = get.call(this);
          if (value) neuter(prop === "contentWindow" ? value : value.defaultView);
          return value;
        },
      });
    }
  }
  const FRAMES = "iframe, frame, frameset, object, embed";
  new MutationObserver((records) => {
    for (const record of records) {
      for (const node of record.addedNodes) {
        if (node.nodeType !== 1) continue;
        if (node.matches(FRAMES)) node.remove();
        else node.querySelectorAll?.(FRAMES).forEach((frame) => frame.remove());
      }
    }
  }).observe(document, { childList: true, subtree: true });
  const host = window.parent;
  const toHost = (message) => host.postMessage({ yap: true, ...message }, "*");
  /** Inputs, messages and responses are JSON. */
  const json = (value) => (value === undefined ? null : JSON.parse(JSON.stringify(value)));

  let handlers = null;
  /** What yap sent before the Plugin registered. */
  const early = [];
  const deliver = (message) => {
    try {
      if (message.type === "open") handlers.open?.(message.input);
      else if (message.type === "settings") handlers.settings?.(message.values);
      else if (message.type === "receive") handlers.receive?.(message.message);
      else if (message.type === "find") handlers.find?.();
      else if (message.type === "head") handlers.head?.(message.id, message.value ?? null);
    } catch (e) {
      console.error("yap: the Plugin failed:", e);
    }
  };

  /** An image in Markdown: the page can't load it (ADR 0009), so it's a placeholder naming it, by its
   *  alt text or else its file name. Both come escaped. */
  const image = (alt, src) => {
    const file = src.startsWith("data:") ? "" : src.split(/[?#]/)[0].split("/").filter(Boolean).pop();
    return `<span class="md-image">Image: ${alt || file || "unnamed"}</span>`;
  };

  const api = {
    /** Says what yap may call: `open(input)`, `receive(message)` and, optionally, `find()`,
     *  `head(id, value)`, when you use an item of the Card's top bar, and `settings(values)`, with
     *  the Plugin's settings, before `open` and when they change. */
    register(object) {
      if (handlers) throw new Error("yap: the Plugin registered twice");
      handlers = object ?? {};
      for (const message of early.splice(0)) deliver(message);
    },
    /** Names the Card's tab. */
    setTitle: (text) => toHost({ type: "title", text: String(text) }),
    /** Puts `items` in the Card's top bar, drawn by yap as its own Cards' are; see docs/plugins/frontend.md. */
    setHead: (items) => toHost({ type: "head", items: json(items) }),
    /** Sends the command that opened the Card a message. */
    send: (message) => toHost({ type: "send", message: json(message) }),
    /** Responds to the command that opened the Card: yap closes the Card. */
    respond: (response) => toHost({ type: "respond", response: json(response) }),
    /** Closes the Card, as its ✕ does: the command that opened it hears it was closed. */
    close: () => toHost({ type: "close" }),
    /** Opens `{ root, path }`, a file of the Workspace, in a new Viewer. yap checks it's one. */
    openFile: (file) => toHost({ type: "openFile", root: String(file?.root ?? ""), path: String(file?.path ?? "") }),
    /** Adds a Reference to the next Prompt or Reply, in a Card with a prompt bar: `{ chip, say,
     *  reply, file }`, see docs/plugins/frontend.md. */
    reference: (reference) => toHost({ type: "reference", reference: json(reference) }),
    /** `text` as HTML, its tokens wrapped in `<span class="t-…">` for the language `path`'s
     *  extension names, in the Theme's colours; escaped text for a language yap doesn't know. */
    highlight: (text, path) => yapHighlight.highlight(String(text), yapHighlight.kindOf(String(path ?? ""))),
    /** `text`, Markdown, as HTML as a Viewer renders it: safe as `innerHTML`, its images placeholders
     *  and its links without an `href`. */
    markdown: (text) => yapMarkdown(String(text), null, image),
  };
  Object.defineProperty(window, "yap", { value: Object.freeze(api), configurable: false, writable: false });

  addEventListener("message", (e) => {
    if (e.source !== host || !e.data?.yap) return;
    const message = e.data;
    if (message.type === "theme") {
      const root = document.documentElement.style;
      for (const [name, value] of Object.entries(message.variables)) root.setProperty(name, value);
      root.setProperty("color-scheme", message.scheme);
    } else if (message.type === "focus") {
      window.focus();
    } else if (handlers) deliver(message);
    else early.push(message);
  });

  // Typed keys stay here, except yap's ⌘ shortcuts (Ctrl+Shift on Linux), and not the ones that edit
  // text. yap handles them as if they were pressed in its own page.
  const MAC = /Mac/i.test(navigator.platform) || /Macintosh/.test(navigator.userAgent);
  const EDITING = new Set(["KeyA", "KeyC", "KeyV", "KeyX", "KeyY", "KeyZ"]);
  addEventListener("keydown", (e) => {
    const cmd = MAC ? e.metaKey : e.ctrlKey && e.shiftKey && !e.metaKey;
    if (!cmd || EDITING.has(e.code)) return;
    toHost({ type: "key", key: e.key, code: e.code, metaKey: e.metaKey, ctrlKey: e.ctrlKey, shiftKey: e.shiftKey, altKey: e.altKey });
  }, true);

  // Using the Card makes it the one used last, as clicking a Card of yap's own does.
  addEventListener("pointerdown", () => toHost({ type: "used" }), true);
  addEventListener("focusin", () => toHost({ type: "used" }), true);

  toHost({ type: "ready" });
})();
