// The Settings Card (⌘,): every Setting with a control of its own, in two scopes, You and This
// Workspace (a Workspace file). It renders what the core says (`settingsView`) and sends each
// change straight back (`changeSetting`): the core checks the value and rewrites the file, so
// nothing here decides what a value may be.

import { h } from "./dom.js";
import { settingsView, changeSetting, resetSettings, installedFonts, editSettings } from "./backend.js";
import { closeCard, nodeOfCard } from "./layout.js";
import { hooks } from "./viewer.js";
import { SETTINGS, iconOf } from "./icons.js";

/** How often an open Settings Card reads the files again, for edits made elsewhere. */
const POLL_MS = 2000;

/** The name each Setting has in the Card. */
const LABELS = {
  "font.family": "Font family",
  "font.size": "Font size",
  zoom: "Zoom",
  defaultAgent: "Default Agent",
  theme: "Theme",
  checkForUpdates: "Updates",
};

/** The scopes, by the name the core gives them. */
const SCOPES = [["you", "You"], ["workspace", "This Workspace"]];

const explain = (e) => String(e?.message ?? e);

/** The description as elements: `code` in backticks is code. */
const withCode = (text) => text.split("`").map((part, i) => (i % 2 ? h("code", {}, part) : part));

/** The installed fonts, asked for once. */
let fonts = null;
const fontList = () => (fonts ??= installedFonts().catch(() => []));

export class SettingsCard {
  kind = "settings";

  constructor() {
    Object.assign(this, { scope: "you", view: null, rows: new Map(), confirming: false, failed: null });
    this.filter = h("input", { placeholder: "Filter the Settings", spellcheck: "false", autocorrect: "off", autocapitalize: "off", "aria-label": "Filter the Settings" });
    this.filter.addEventListener("input", () => this.paintRows());
    this.filter.addEventListener("keydown", (e) => {
      if (e.key !== "Escape") return;
      e.stopPropagation();
      if (this.filter.value) { this.filter.value = ""; this.paintRows(); } else closeCard(nodeOfCard(this));
    });
    this.scopes = h("div", { class: "seg" });
    this.where = h("div", { class: "swhere" });
    this.banner = h("div", { class: "sbanner", hidden: true });
    this.list = h("div", { class: "slist" });
    this.none = h("div", { class: "none", hidden: true }, "No Setting matches");
    this.foot = h("div", { class: "sfoot" });
    this.datalist = h("datalist", { id: `fonts-${Math.random().toString(36).slice(2)}` });
    this.head = h("div", { class: "toolbar head" }, h("span", { class: "grip" }, "⠿"), iconOf(SETTINGS), h("b", {}, "Settings"), h("div", { class: "spacer" }),
      ...hooks.headButtons(this),
      h("button", { class: "chip", title: "Close (Esc)", onclick: () => closeCard(nodeOfCard(this)) }, "✕"));
    const top = h("div", { class: "stop" }, h("label", { class: "qrow" }, this.filter), this.scopes);
    this.el = h("div", { class: "card settings" }, this.head,
      h("div", { class: "sview" }, top, this.where, this.banner, h("div", { class: "sscroll" }, this.list, this.none, this.foot), this.datalist));
    this.load();
    fontList().then((names) => this.datalist.replaceChildren(...names.map((name) => h("option", { value: name }))));
    this.timer = setInterval(() => { if (this.el.isConnected && document.hasFocus()) this.load(); }, POLL_MS);
    this.onFocus = () => this.load();
    addEventListener("focus", this.onFocus);
  }

  closable() { return true; }
  label() { return "Settings"; }
  title() { return "The Settings"; }
  iconEl() { return iconOf(SETTINGS); }
  saved() { return { kind: "settings" }; }
  findable() { this.focus(); return false; }
  focus() { this.filter.focus(); this.filter.select(); }
  dispose() {
    clearInterval(this.timer);
    removeEventListener("focus", this.onFocus);
  }

  /** Esc closes the Card while the cursor isn't in a field. */
  onKey(e) {
    if (e.key !== "Escape") return false;
    closeCard(nodeOfCard(this));
    return true;
  }

  /** Reads the Settings again, and shows what changed. */
  async load() {
    let view;
    try {
      view = await settingsView();
    } catch (e) {
      this.failed = explain(e);
      this.paint();
      return;
    }
    this.failed = null;
    if (JSON.stringify(view) === JSON.stringify(this.view)) return;
    this.view = view;
    // Without a Workspace file, This Workspace is gone.
    if (!view.workspace) this.scope = "you";
    this.paint();
  }

  /** The scope's file as the core says: `{ file, error, values }`. */
  current() { return this.view?.[this.scope]; }

  /** Whether the Card may write the file: it's read and is valid JSON. */
  writable() { return !!this.current() && !this.current().error; }

  /** Sends a change of Setting `key` (`value` null removes it), then shows the result. */
  async change(key, value) {
    try {
      await changeSetting(this.scope, key, value);
      this.rows.get(key)?.failed(null);
    } catch (e) {
      this.rows.get(key)?.failed(explain(e));
    }
    await this.load();
    // The row that failed shows what's in the file again.
    this.paint();
  }

  paint() {
    const view = this.view;
    if (!view) {
      this.banner.hidden = !this.failed;
      this.banner.textContent = this.failed ?? "";
      return;
    }
    this.scopes.replaceChildren(...(view.workspace ? SCOPES.map(([key, name]) => h("button", { class: key === this.scope ? "on" : "", onclick: () => { this.scope = key; this.confirming = false; this.paint(); } }, name)) : []));
    this.scopes.hidden = !view.workspace;
    const scope = this.current();
    this.where.replaceChildren(scope.file ?? "", " ", this.editLink());
    this.banner.hidden = !scope.error && !this.failed;
    this.banner.replaceChildren(...(this.failed ? [this.failed] : scope.error ? [`${scope.file ?? "The file"}: ${scope.error}. yap doesn't change it until it's valid JSON. `, this.editLink()] : []));
    if (!this.rows.size) {
      for (const info of view.settings) {
        const row = settingRow(this, info);
        this.rows.set(info.key, row);
        this.list.append(row.el);
      }
    }
    for (const info of view.settings) {
      const state = scope.values.find((s) => s.key === info.key);
      // A Workspace file has no say in what's yours alone.
      if (!state) continue;
      const overridden = this.scope === "you" && !!this.view.you.values.find((s) => s.key === info.key)?.overridden;
      this.rows.get(info.key).update({ info, state, overridden, writable: this.writable(), scope: this.scope, themes: view.themes, defaults: { light: view.default_light, dark: view.default_dark }, inUse: scope.theme_in_use });
    }
    this.paintRows();
    this.paintFoot();
  }

  /** The link that opens the file of the scope in your editor. */
  editLink() {
    const workspace = this.scope === "workspace";
    return h("button", { class: "link", onclick: () => editSettings(this.scope).catch((e) => this.say(explain(e))) }, workspace ? "Edit the Workspace file" : "Edit settings.json");
  }

  say(text) {
    this.failed = text;
    this.paint();
  }

  /** Shows the rows that are in this scope and match the filter. */
  paintRows() {
    const words = this.filter.value.toLowerCase().split(/\s+/).filter(Boolean);
    let shown = 0;
    for (const info of this.view?.settings ?? []) {
      const row = this.rows.get(info.key);
      if (!row) continue;
      const text = `${LABELS[info.key]} ${info.key} ${info.description}`.toLowerCase();
      const visible = !(this.scope === "workspace" && info.you_only) && words.every((w) => text.includes(w));
      row.el.hidden = !visible;
      if (visible) shown++;
    }
    this.none.hidden = shown > 0 || !this.view;
  }

  /** The foot: Reset all settings, which asks first. */
  paintFoot() {
    const name = this.scope === "you" ? "your settings file" : "this Workspace's Settings";
    const reset = async () => {
      this.confirming = false;
      try {
        await resetSettings(this.scope);
        this.failed = null;
      } catch (e) {
        this.failed = explain(e);
      }
      await this.load();
      this.paint();
    };
    this.foot.replaceChildren(this.confirming
      ? h("span", { class: "ask" }, `Remove every Setting from ${name}? `,
        h("button", { class: "chip danger", disabled: !this.writable(), onclick: reset }, "Reset all settings"),
        h("button", { class: "chip", onclick: () => { this.confirming = false; this.paintFoot(); } }, "Cancel"))
      : h("button", { class: "chip", disabled: !this.writable(), onclick: () => { this.confirming = true; this.paintFoot(); } }, "Reset all settings"));
  }
}

/** The row of one Setting: its name, description and control, and a button that resets it. */
function settingRow(card, info) {
  const { key } = info;
  const note = h("div", { class: "snote" });
  const problem = h("div", { class: "sprob" });
  const reset = h("button", { class: "chip reset", title: "Reset to the default", onclick: () => card.change(key, null) }, "Reset");
  const control = CONTROLS[key](card, info);
  const el = h("div", { class: "srow", "data-key": key },
    h("div", { class: "shead" }, h("b", {}, LABELS[key]), h("code", { class: "skey" }, key), problem),
    h("div", { class: "sdesc" }, withCode(info.description)),
    h("div", { class: "sctl" }, control.el, reset),
    note);
  let failed = null;
  const row = {
    el,
    failed(text) { failed = text; problem.textContent = text ?? ""; },
    update(now) {
      const { state, overridden, writable, scope } = now;
      const text = failed ?? state.problem;
      problem.textContent = text ?? "";
      problem.hidden = !text;
      el.classList.toggle("bad", !!text);
      el.classList.toggle("set", state.value != null);
      reset.disabled = !writable || state.value == null;
      reset.title = scope === "you" ? "Reset to the default" : "Stop overriding it in this Workspace";
      note.textContent = overridden ? "This Workspace's file overrides it, so the window doesn't use yours." : "";
      note.hidden = !overridden;
      control.update(state.shown, writable, now);
    },
  };
  return row;
}

// ---------- the controls ----------
// Each takes the card and the Setting's info, and gives `{ el, update(shown, writable, now) }`.

/** A text field for a Setting: it sends what you typed when you leave it or press Enter. Emptied, the Setting resets. */
function textControl(card, info, { list = false } = {}) {
  const input = h("input", { class: "stext", spellcheck: "false", autocorrect: "off", autocapitalize: "off", "aria-label": LABELS[info.key] });
  if (list) input.setAttribute("list", card.datalist.id);
  input.addEventListener("change", () => card.change(info.key, input.value.trim() === "" ? null : input.value.trim()));
  input.addEventListener("keydown", (e) => { if (e.key === "Enter") input.blur(); });
  return {
    el: input,
    update(shown, writable) {
      input.disabled = !writable;
      input.placeholder = String(info.default);
      // What you're typing isn't replaced under you.
      if (document.activeElement !== input) input.value = String(shown);
    },
  };
}

/** A number field: what isn't a number is refused, and the field shows the Setting again. */
function numberControl(card, info, { min, max, step, unit = "" }) {
  const input = h("input", { class: "snum", type: "number", min, max, step, "aria-label": LABELS[info.key] });
  let current = "";
  input.addEventListener("change", () => {
    const text = input.value.trim();
    // Not a number (a number field says "" for what it can't read): the Setting stays, and only Reset removes it.
    if (text === "" || !Number.isFinite(Number(text))) {
      input.value = current;
      card.rows.get(info.key)?.failed(`${LABELS[info.key]} takes a number`);
      return;
    }
    card.change(info.key, Number(text));
  });
  input.addEventListener("keydown", (e) => { if (e.key === "Enter") input.blur(); });
  return {
    el: h("span", { class: "snumwrap" }, input, unit ? h("span", { class: "unit" }, unit) : ""),
    update(shown, writable) {
      input.disabled = !writable;
      current = String(shown);
      if (document.activeElement !== input) input.value = current;
    },
  };
}

/** An on-off switch. */
function switchControl(card, info) {
  const button = h("button", { class: "switch", role: "switch", type: "button", "aria-label": LABELS[info.key] }, h("span", { class: "knob" }));
  const label = h("span", { class: "swlabel" });
  let on = true;
  button.addEventListener("click", () => card.change(info.key, !on));
  return {
    el: h("span", { class: "sswitch" }, button, label),
    update(shown, writable) {
      on = shown === true;
      button.setAttribute("aria-checked", String(on));
      button.disabled = !writable;
      label.textContent = on ? "On" : "Off";
    },
  };
}

/** The Theme: how to pick (one Theme, or one for light and one for dark, following the system or not), and
 *  each Theme previewed with its own colours. */
function themeControl(card) {
  const el = h("div", { class: "stheme" });
  /** What `theme` says, as `{ mode, name, light, dark }`: mode "named" for a plain name. */
  const parts = (shown, defaults) => (typeof shown === "string"
    ? { mode: "named", name: shown }
    : { mode: shown.mode ?? "system", light: shown.light ?? defaults.light, dark: shown.dark ?? defaults.dark });
  const value = (p) => (p.mode === "named" ? p.name : { mode: p.mode, light: p.light, dark: p.dark });
  const kinds = [["named", "One Theme"], ["system", "Follow the system"], ["light", "Always light"], ["dark", "Always dark"]];
  return {
    el,
    update(shown, writable, { themes, defaults, inUse }) {
      const now = parts(shown, defaults);
      const by = (name) => themes.find((t) => t.name === name);
      const pick = (next) => card.change("theme", value(next));
      const setMode = (mode) => {
        if (mode === now.mode) return;
        if (mode !== "named") {
          const light = now.mode === "named" ? (by(now.name)?.appearance === "light" ? now.name : defaults.light) : now.light;
          const dark = now.mode === "named" ? (by(now.name)?.appearance === "dark" ? now.name : defaults.dark) : now.dark;
          pick({ mode, light, dark });
        } else {
          // The Theme the core says is in use now, whichever mode picked it.
          pick({ mode, name: inUse });
        }
      };
      const tiles = (names, current, onPick) => h("div", { class: "tiles" }, names.map((t) => themeTile(t, t.name === current, writable, () => onPick(t.name))));
      const withAppearance = (appearance) => themes.filter((t) => t.appearance === appearance);
      const section = (title, body, used) => h("div", { class: "tsec" }, h("div", { class: "ttitle" }, title, used ? h("span", { class: "inuse" }, "in use") : ""), body);
      el.replaceChildren(
        h("div", { class: "seg" }, kinds.map(([mode, name]) => h("button", { class: mode === now.mode ? "on" : "", disabled: !writable, onclick: () => setMode(mode) }, name))),
        ...(now.mode === "named"
          ? [tiles(themes, now.name, (name) => pick({ mode: "named", name }))]
          : [section("Light Theme", tiles(withAppearance("light"), now.light, (light) => pick({ ...now, light })), now.mode !== "dark"),
            section("Dark Theme", tiles(withAppearance("dark"), now.dark, (dark) => pick({ ...now, dark })), now.mode !== "light")]));
    },
  };
}

/** One Theme previewed: a mini window in its colours, and its name. */
function themeTile(theme, on, writable, onPick) {
  const c = (key) => theme.colors[key];
  const dots = ["red", "green", "yellow", "blue", "magenta", "cyan"].map((name) => h("i", { style: `background:${c(`terminal.${name}`)}` }));
  const preview = h("div", { class: "swatch", style: `background:${c("terminal.background")};color:${c("terminal.foreground")};border-color:${c("cardBorder")}` },
    h("div", { class: "pline" }, h("span", { style: `color:${c("terminal.green")}` }, "$ "), "yap ", h("span", { style: `color:${c("syntax.string")}` }, "\"hi\"")),
    h("div", { class: "pline" }, h("span", { style: `color:${c("syntax.keyword")}` }, "fn "), h("span", { style: `color:${c("syntax.type")}` }, "main"), h("span", { style: `color:${c("syntax.comment")}` }, " // run")),
    h("div", { class: "pdots" }, dots, h("i", { class: "acc", style: `background:${c("accent")}` })));
  return h("button", { class: "tile" + (on ? " on" : ""), type: "button", disabled: !writable, "aria-pressed": String(on), title: `${theme.name}: made for ${theme.appearance}`, onclick: onPick },
    preview, h("span", { class: "tname" }, theme.name, h("span", { class: "tapp" }, theme.appearance)));
}

const CONTROLS = {
  "font.family": (card, info) => textControl(card, info, { list: true }),
  "font.size": (card, info) => numberControl(card, info, { min: 4, max: 100, step: 1 }),
  zoom: (card, info) => numberControl(card, info, { min: 50, max: 200, step: 10, unit: "%" }),
  defaultAgent: (card, info) => textControl(card, info),
  theme: (card) => themeControl(card),
  checkForUpdates: (card, info) => switchControl(card, info),
};
