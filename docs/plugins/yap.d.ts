// Type declarations for the `yap` object a Plugin's Frontend gets: interface 1.
// See docs/plugins/frontend.md for what each call does.
//
// Point your editor at this file for completion and checks in plain JavaScript:
//   /// <reference path="yap.d.ts" />
// at the top of plugin.js, or "include": ["plugin.js", "yap.d.ts"] in a jsconfig.json.

declare namespace Yap {
  /** Any JSON value: inputs, messages and responses are JSON, which yap passes on unread. */
  type Json = null | boolean | number | string | Json[] | { [key: string]: Json };

  /** JSON coming in, in the shape the Plugin chose: `any`, so a Plugin reads it without casts.
   *  Check it as you would any input. */
  type Incoming = any;

  /** What yap may call. Every handler is optional. */
  interface Handlers {
    /**
     * The Plugin's settings, as `plugin.json` declares them, by key, as they apply in the window:
     * called before `open`, and again whenever one changes. Not called when it declares none.
     */
    settings?(values: Record<string, unknown>): void;
    /** Draw the Card for `input`: the JSON the command or Action gave, or `null` from the Search.
     *  Without a Backend, an Action that reuses the Card calls it again. */
    open?(input: Incoming): void;
    /** A message: from the command line without a Backend, from the Backend with one. */
    receive?(message: Incoming): void;
    /** ⌘F (Ctrl+Shift+F on Linux) in the Card. */
    find?(): void;
    /** An item of the top bar with this `id` was used. `value` is the chosen option's for `pick`
     *  and `switch`, `null` for the rest. */
    head?(id: string, value: string | null): void;
  }

  /** An option of a `pick` or `switch`. `label` defaults to `value`. */
  interface Option {
    value: string;
    label?: string;
  }

  /** Fields every item of the top bar may have. */
  interface Item {
    /** Its tooltip, up to 2000 characters. */
    title?: string;
  }

  /** A step button, such as "‹", drawn in front of the Card's icon. */
  interface Nav extends Item {
    kind: "nav";
    id: string;
    label: string;
    disabled?: boolean;
  }

  /** A button. */
  interface Button extends Item {
    kind: "button";
    id: string;
    label: string;
    disabled?: boolean;
  }

  /** A menu showing the option whose `value` is `value`. Hidden with fewer than two options. */
  interface Pick extends Item {
    kind: "pick";
    id: string;
    value: string;
    options: Option[];
  }

  /** A row of buttons, of which the one whose `value` is `value` is on. */
  interface Switch extends Item {
    kind: "switch";
    id: string;
    value: string;
    options: Option[];
  }

  /** What the Card is narrowed to, with a ✕ whose tooltip is `clear`. The ✕ calls `head(id, null)`. */
  interface Filter extends Item {
    kind: "filter";
    id: string;
    label: string;
    clear?: string;
  }

  /** Muted text, dropped first when the Card is narrow. */
  interface Note extends Item {
    kind: "note";
    label: string;
  }

  /** Pushes the items after it to the right. */
  interface Spacer {
    kind: "spacer";
  }

  /** An item of the Card's top bar. yap keeps 30, and cuts ids and labels to 80 characters. */
  type HeadItem = Nav | Button | Pick | Switch | Filter | Note | Spacer;

  /** A file of the Workspace: the root of one of its Places, and a path inside it. */
  interface File {
    root: string;
    path: string;
  }

  /** A Reference for the prompt bar's next Prompt or Reply, in a Card with `"promptBar": true`. */
  interface Reference {
    /** What the prompt bar shows, up to 80 characters. */
    chip: string;
    /** What a Prompt says for it. With `file`, `{path}` becomes the file's path. */
    say: string;
    /** What a Reply carries for it. */
    reply?: {
      commit?: string;
      path?: string;
      lines?: string;
      quote?: string;
      /** The Plugin's own JSON, which yap passes on unread: the Reply's Reference carries it with
       *  the Plugin's name. Up to about 1 MB, or the Reference is dropped. */
      data?: Json;
    };
    /** The file it's about. */
    file?: File;
  }

  /** The interface, as `window.yap`. */
  interface Api {
    /** Says what yap may call. Once: a second call throws. */
    register(handlers: Handlers): void;
    /** Names the Card's tab. */
    setTitle(text: string): void;
    /** Puts `items` in the Card's top bar, replacing those before. */
    setHead(items: HeadItem[]): void;
    /** Sends the waiting command a message, or with a Backend the Backend. */
    send(message: Json): void;
    /** Ends the Card with `response`, and yap closes it. With a Backend, the Backend gets it. */
    respond(response: Json): void;
    /** Closes the Card without a response: a waiting command prints `Closed: …`. */
    close(): void;
    /** Opens a file of the Workspace to look at it, in the Loose Viewer unless a Viewer shows it already. */
    openFile(file: File): void;
    /** Adds a Reference to the prompt bar. Does nothing without one. */
    reference(reference: Reference): void;
    /** `text` as HTML in yap's syntax colours, for the language `path`'s extension names. */
    highlight(text: string, path: string): string;
    /** `text`, Markdown, as HTML as a Viewer renders it, safe to set as `innerHTML`. Images become
     *  `<span class="md-image">`, and links are `<a data-href>`, which go nowhere. */
    markdown(text: string): string;
  }
}

declare const yap: Yap.Api;
