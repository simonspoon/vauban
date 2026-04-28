//! Static GUI bundle served by the viewer skin.
//!
//! Single self-contained `INDEX_HTML` string: dark-mode shell + a real
//! [tldraw](https://tldraw.dev) canvas embed mounted via ESM module
//! imports. SSE `WatchEvent` drives shape sync; double-click round-trips
//! a label rename through `ApplyUserEdit`.
//!
//! Engine: tldraw (per SPEC §Design "tldraw embed in HTML shell" and
//! §architecture "static tldraw bundle"). React + ReactDOM + tldraw are
//! pulled in via an ES-module import map from `esm.sh`; the bundle
//! itself remains a single static HTML string with no Rust-side build
//! step. `@dagrejs/dagre` is loaded the same way for autolayout.
//!
//! Contract pin: FROZEN_CONTRACT_REF
//!   sha=6c069cad4c75882ee75d2cfa4c64edfedfff89e8 version=0.1.0
//!
//! ## Screens (per SPEC §Design)
//!
//! Each screen is a top-level region toggled by JS via the `data-screen`
//! attribute on `<body>`:
//!
//!   - `data-screen="loading"`  — initial bootstrap, awaiting first GET.
//!   - `data-screen="canvas"`   — file bound, items render in tldraw.
//!   - `data-screen="empty"`    — no `?path=` query: scratch prompt.
//!   - `data-screen="schema"`   — GET /api/canvas returned 409 SchemaMismatch.
//!   - `data-screen="error"`    — GET failed with any other status.
//!
//! The reconnect-banner screen is a peer overlay flagged via
//! `data-degraded="true"` on `<body>` (visible across any screen).
//!
//! ## States (per SPEC §Design)
//!
//! Status badge in the header tracks the live state:
//!
//!   - `loading`   — fetch in flight.
//!   - `empty`     — canvas has zero items (or scratch).
//!   - `success`   — items rendered, SSE connected.
//!   - `degraded`  — SSE disconnected, last snapshot still visible,
//!     reconnect banner showing.
//!   - `error`     — fetch or render failure.
//!
//! ## Gestures → Commands
//!
//!   - page load with `?path=` → `GET /api/canvas`            (Command::GetCanvas)
//!   - page load with `?path=` → `GET /api/canvas/watch` (SSE)(Command::WatchCanvas)
//!   - drag a node              → `POST /api/canvas/pin`       (Command::PinItem)
//!   - inline label edit (Enter) → `POST /api/canvas/apply_user_edit`
//!     on the selected vauban shape's label (Command::ApplyUserEdit)
//!   - "retry" buttons          → re-runs `GET /api/canvas`
//!   - reconnect banner click   → re-opens EventSource
//!   - layout button            → re-runs dagre over current shapes
//!   - fit button               → editor.zoomToFit()
//!
//! No invented state. Every visible field comes from `CanvasState` or
//! `WatchEvent`. Edits round-trip through `ApplyUserEdit` / `PinItem`;
//! the next SSE patch is the source of truth.
//!
//! ## CanvasItem → tldraw shape mapping
//!
//!   node (rect)      → geo: rectangle
//!   node (pill)      → geo: oval
//!   node (ellipse)   → geo: ellipse
//!   node (diamond)   → geo: diamond
//!   node (cloud)     → geo: cloud
//!   node (sticky)    → note (sticky)
//!   edge             → arrow (style: solid|dashed|dotted; head: arrow|none|both)
//!                       — bound to from/to shapes via createBindings so
//!                         connections track node moves
//!   annotation       → note (yellow sticky), labelled with text
//!   label            → text shape, anchored offset from target
//!   group            → frame
//!
//! ## Layout strategy
//!
//! Initial render: dagre `LR` directed-graph layout over nodes + edges
//! gives every node a position. Subsequent renders preserve user-moved
//! positions: only newly arriving items get auto-positioned (placed at
//! the row below the lowest existing node). Server-stored Pins (from
//! prior sessions or other watchers) override dagre on initial render.
//!
//! ## Persistence of user moves
//!
//! Drag-end on a vauban shape → debounced POST `/api/canvas/pin` →
//! server writes `LayoutSidecar.pins[id]` and broadcasts
//! `PatchOp::Pin`. Other watchers receive the patch and snap to the new
//! position. Local clients ignore their own echo (we track in-flight ids).
//!
//! `data-touched=label` and `data-owner=user` markers ride alongside on
//! the host node's data attributes for the `__vauban` test harness.
//! tldraw colour overrides: touched → yellow, user-owned → light-blue.
//!
//! ## Licensing note (carried in viewer About + README)
//!
//! tldraw ships under a SaaS license with a "Made with tldraw"
//! attribution requirement when used outside paid plans. v1 declines
//! to take a paid plan; the About panel + README carry the
//! attribution per SPEC §Non-functional.licensing.
//!
//! ## A11y baseline
//!
//!   - Every actionable element has a visible label or `aria-label`.
//!   - All interactive elements are reachable via Tab.
//!   - Status badge uses `role="status"` + `aria-live="polite"`.
//!   - Reconnect banner uses `role="alert"`.
//!   - tldraw host carries `aria-label` describing the canvas region.

pub const INDEX_HTML: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>vauban — canvas</title>
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <link rel="stylesheet" href="https://esm.sh/tldraw@2/tldraw.css" />
  <style>
    :root {
      color-scheme: dark;
      --bg-0: #0f0f10;
      --bg-1: #131316;
      --bg-2: #1a1a1f;
      --bg-3: #25252b;
      --line: #2a2a31;
      --line-2: #3a3a44;
      --fg-0: #ededf0;
      --fg-1: #b8b8c2;
      --fg-2: #8b8b95;
      --fg-3: #5a5a64;
      --accent: #93c5fd;
      --accent-2: #60a5fa;
      --good: #86efac;
      --good-bg: #14532d;
      --warn: #fde68a;
      --warn-bg: #78350f;
      --bad: #fca5a5;
      --bad-bg: #7f1d1d;
      --user: #93c5fd;
      --agent: #c4b5fd;
    }
    * { box-sizing: border-box; }
    body {
      background: var(--bg-0); color: var(--fg-0); margin: 0;
      font-family: ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif;
      display: flex; flex-direction: column;
      height: 100vh; overflow: hidden;
    }

    /* ----- header ----- */
    header {
      padding: 8px 14px;
      border-bottom: 1px solid var(--line);
      font-size: 13px; color: var(--fg-1);
      display: flex; align-items: center; gap: 14px;
      flex: 0 0 auto;
      background: var(--bg-1);
    }
    header .brand {
      display: flex; align-items: baseline; gap: 8px;
      min-width: 0;
    }
    header .title { font-weight: 600; color: var(--fg-0); letter-spacing: 0.2px; }
    header .path {
      color: var(--fg-2); font-size: 12px;
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
      max-width: 380px;
    }
    header .spacer { flex: 1; }
    header .right { display: flex; align-items: center; gap: 6px; }

    .tool-btn {
      background: var(--bg-2); color: var(--fg-1);
      border: 1px solid var(--line);
      border-radius: 6px; padding: 5px 10px;
      font-size: 12px; cursor: pointer;
      font-family: inherit;
      display: inline-flex; align-items: center; gap: 6px;
      transition: border-color 80ms ease, color 80ms ease, background 80ms ease;
    }
    .tool-btn:hover { color: var(--fg-0); border-color: var(--line-2); background: var(--bg-3); }
    .tool-btn:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
    .tool-btn[disabled] { opacity: 0.5; cursor: not-allowed; }
    .tool-btn .ico {
      width: 14px; height: 14px;
      display: inline-block; flex: 0 0 auto;
    }

    #status {
      font-size: 11px; color: var(--fg-2);
      background: var(--bg-2); padding: 4px 10px; border-radius: 6px;
      border: 1px solid var(--line);
      display: inline-flex; align-items: center; gap: 6px;
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    }
    #status::before {
      content: ""; width: 6px; height: 6px; border-radius: 50%;
      background: currentColor;
    }
    #status[data-state="success"]  { color: var(--good); border-color: var(--good-bg); }
    #status[data-state="degraded"] { color: var(--warn); border-color: var(--warn-bg); }
    #status[data-state="error"]    { color: var(--bad);  border-color: var(--bad-bg); }
    #status[data-state="loading"]  { color: var(--accent); border-color: #1e3a8a; }
    #status[data-state="empty"]    { color: var(--fg-2); }

    #banner {
      display: none;
      padding: 8px 14px; background: #422006; color: var(--warn);
      font-size: 12px;
      border-bottom: 1px solid var(--warn-bg);
      cursor: pointer;
    }
    body[data-degraded="true"] #banner { display: block; }
    #banner:focus { outline: 2px solid var(--warn); outline-offset: -2px; }

    /* ----- main split: canvas + sidebar ----- */
    main {
      flex: 1; position: relative; overflow: hidden;
      display: flex; min-height: 0;
    }

    #canvas-screen {
      display: block;
      flex: 1; min-width: 0;
      position: relative;
    }
    #tldraw-host {
      width: 100%; height: 100%; position: relative;
      background: var(--bg-0);
    }
    /* tldraw chrome polish for dark theme */
    #tldraw-host .tl-background { background-color: var(--bg-0) !important; }
    #tldraw-host .tlui-button { font-family: inherit; }

    /* ----- sidebar (item list + presence) ----- */
    aside#sidebar {
      flex: 0 0 260px;
      border-left: 1px solid var(--line);
      background: var(--bg-1);
      display: flex; flex-direction: column;
      overflow: hidden;
    }
    body[data-sidebar="closed"] aside#sidebar { display: none; }

    aside#sidebar .sect {
      padding: 12px 14px;
      border-bottom: 1px solid var(--line);
    }
    aside#sidebar h3 {
      margin: 0 0 8px 0;
      font-size: 11px; text-transform: uppercase; letter-spacing: 0.12em;
      color: var(--fg-3); font-weight: 600;
    }
    aside#sidebar .legend {
      display: flex; flex-direction: column; gap: 6px;
      font-size: 12px; color: var(--fg-1);
    }
    aside#sidebar .legend .row { display: flex; align-items: center; gap: 8px; }
    aside#sidebar .legend .swatch {
      width: 12px; height: 12px; border-radius: 3px; border: 1px solid var(--line-2);
    }
    aside#sidebar .legend .swatch.user    { background: #2c5282; border-color: var(--user); }
    aside#sidebar .legend .swatch.agent   { background: #4a3a78; border-color: var(--agent); }
    aside#sidebar .legend .swatch.touched { background: #5a4a14; border-color: var(--warn); }

    aside#sidebar .items {
      flex: 1; overflow-y: auto;
      padding: 10px 8px;
    }
    aside#sidebar .item {
      display: flex; align-items: center; gap: 8px;
      padding: 6px 8px; border-radius: 4px;
      font-size: 12px; cursor: pointer;
      color: var(--fg-1);
      border: 1px solid transparent;
    }
    aside#sidebar .item:hover { background: var(--bg-2); color: var(--fg-0); }
    aside#sidebar .item .pill {
      font-size: 9px; text-transform: uppercase; letter-spacing: 0.1em;
      padding: 2px 5px; border-radius: 3px;
      background: var(--bg-3); color: var(--fg-2);
      flex: 0 0 auto;
    }
    aside#sidebar .item .pill.user    { background: #1e3a5f; color: var(--user); }
    aside#sidebar .item .pill.agent   { background: #2d2548; color: var(--agent); }
    aside#sidebar .item .label {
      flex: 1; min-width: 0;
      overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
    }
    aside#sidebar .item.touched .label { color: var(--warn); }
    aside#sidebar .empty-hint {
      padding: 16px; font-size: 12px; color: var(--fg-3);
      text-align: center;
    }

    aside#sidebar .activity {
      max-height: 140px; overflow-y: auto;
      font-size: 11px; color: var(--fg-2);
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      display: flex; flex-direction: column; gap: 3px;
    }
    aside#sidebar .activity .row { line-height: 1.4; }
    aside#sidebar .activity .ts { color: var(--fg-3); }

    /* ----- screen: empty / schema / error / loading ----- */
    #empty-screen, #schema-screen, #error-screen, #loading-screen {
      display: none;
      position: absolute; inset: 0;
      flex-direction: column; align-items: center; justify-content: center;
      padding: 24px; text-align: center;
      background: rgba(15, 15, 16, 0.96);
      z-index: 5;
    }
    body[data-screen="empty"]   #empty-screen,
    body[data-screen="schema"]  #schema-screen,
    body[data-screen="error"]   #error-screen,
    body[data-screen="loading"] #loading-screen { display: flex; }

    .panel {
      max-width: 480px;
      background: var(--bg-1); border: 1px solid var(--line);
      border-radius: 10px;
      padding: 28px;
      box-shadow: 0 12px 32px -12px rgba(0,0,0,0.6);
    }
    .panel h2 { margin: 0 0 10px 0; font-size: 16px; color: var(--fg-0); font-weight: 600; }
    .panel p  { margin: 0 0 12px 0; font-size: 13px; color: var(--fg-1); line-height: 1.5; }
    .panel code {
      display: block;
      background: var(--bg-0); border: 1px solid var(--line); border-radius: 5px;
      padding: 8px 10px; font-size: 12px; color: var(--accent);
      margin: 8px 0; word-break: break-all;
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    }
    .panel button {
      background: var(--bg-2); color: var(--fg-0);
      border: 1px solid var(--line-2); border-radius: 6px;
      padding: 7px 14px; font-size: 12px;
      cursor: pointer; font-family: inherit;
    }
    .panel button:hover  { border-color: var(--accent); color: var(--accent); }
    .panel button:focus  { outline: 2px solid var(--accent); outline-offset: 2px; }

    #schema-screen .panel  { border-color: var(--bad-bg); }
    #schema-screen .panel h2 { color: var(--bad); }
    #error-screen  .panel  { border-color: var(--bad-bg); }
    #error-screen  .panel h2 { color: var(--bad); }

    /* ----- about / engine attribution overlay ----- */
    #about-screen {
      display: none;
      position: absolute; inset: 0;
      align-items: center; justify-content: center;
      background: rgba(15, 15, 16, 0.85);
      z-index: 10;
    }
    body[data-about="open"] #about-screen { display: flex; }

    .sr-only {
      position: absolute; width: 1px; height: 1px; padding: 0; margin: -1px;
      overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; border: 0;
    }

    .ico-arrow { background: currentColor; mask: url("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'><path d='M2 2v5h2V5.4l4.3 4.3-1.4 1.4L11.6 14 14 11.6 9.6 7l1.4-1.4L7 1.3 5.4 3H7V2z'/></svg>") center/contain no-repeat; -webkit-mask: url("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'><path d='M2 2v5h2V5.4l4.3 4.3-1.4 1.4L11.6 14 14 11.6 9.6 7l1.4-1.4L7 1.3 5.4 3H7V2z'/></svg>") center/contain no-repeat; }
  </style>
</head>
<body data-screen="loading" data-degraded="false" data-about="closed" data-engine="tldraw" data-sidebar="open">
  <header>
    <div class="brand">
      <span class="title">vauban</span>
      <span class="path" id="path-label" aria-label="current canvas path"></span>
    </div>
    <div class="spacer"></div>
    <div class="right">
      <button type="button" class="tool-btn" id="layout-btn"
              aria-label="auto-layout: re-run dagre layout over the canvas"
              title="auto-layout">layout</button>
      <button type="button" class="tool-btn" id="fit-btn"
              aria-label="fit canvas to view"
              title="fit to view">fit</button>
      <button type="button" class="tool-btn" id="sidebar-toggle"
              aria-label="toggle item sidebar"
              title="toggle sidebar">items</button>
      <button type="button" class="tool-btn" id="about-toggle"
              aria-label="about vauban — engine + license attribution">about</button>
      <span id="status"
            role="status"
            aria-live="polite"
            data-state="loading">connecting</span>
    </div>
  </header>

  <div id="banner"
       role="alert"
       tabindex="0"
       aria-label="file-watch reconnecting; click to retry now">
    file-watch disconnected — retrying… (click to retry now)
  </div>

  <main>
    <!-- screen: canvas (default once data lands) -->
    <section id="canvas-screen" aria-label="canvas">
      <div id="tldraw-host"
           data-engine="tldraw"
           role="application"
           aria-label="tldraw canvas — vauban shapes; drag a node to move; double-click a label to edit"></div>
      <span class="sr-only" id="item-count" aria-live="polite"></span>

      <!-- screen: loading -->
      <section id="loading-screen" aria-label="loading canvas">
        <div class="panel">
          <h2>loading…</h2>
          <p>fetching canvas state.</p>
        </div>
      </section>

      <!-- screen: empty / scratch -->
      <section id="empty-screen" aria-label="scratch canvas — no file bound">
        <div class="panel">
          <h2>scratch canvas</h2>
          <p>no file bound. pass <code>?path=foo.canvas.json</code> in the url to bind a file.</p>
          <p>or emit one from the cli:</p>
          <code>vauban-cli emit --canvas foo.canvas.json &lt; snapshot.json</code>
        </div>
      </section>

      <!-- screen: schema-mismatch -->
      <section id="schema-screen" aria-label="schema mismatch error">
        <div class="panel">
          <h2>schema mismatch</h2>
          <p id="schema-detail">canvas file uses a schema this build cannot read.</p>
          <p>upgrade vauban or recreate the canvas at the current schema version.</p>
          <button type="button" id="schema-retry">retry</button>
        </div>
      </section>

      <!-- screen: generic error -->
      <section id="error-screen" aria-label="canvas error">
        <div class="panel">
          <h2>error</h2>
          <p id="error-detail">could not load canvas.</p>
          <button type="button" id="error-retry">retry</button>
        </div>
      </section>
    </section>

    <aside id="sidebar" aria-label="item sidebar">
      <div class="sect">
        <h3>presence</h3>
        <div class="legend">
          <div class="row"><span class="swatch agent"></span>agent-emitted</div>
          <div class="row"><span class="swatch user"></span>user-owned</div>
          <div class="row"><span class="swatch touched"></span>user-touched field</div>
        </div>
      </div>
      <div class="sect">
        <h3>activity</h3>
        <div class="activity" id="activity-log" aria-live="polite"></div>
      </div>
      <div class="sect" style="flex:1; display:flex; flex-direction:column; padding:0; overflow:hidden;">
        <h3 style="padding:12px 14px 0;">items <span id="item-count-badge" style="color:var(--fg-3); margin-left:6px;">0</span></h3>
        <div class="items" id="item-list"></div>
      </div>
    </aside>

    <!-- about overlay: engine + license attribution -->
    <section id="about-screen" aria-label="about vauban">
      <div class="panel">
        <h2>vauban — canvas</h2>
        <p>engine: <strong>tldraw</strong> via ES module imports. autolayout via <strong>@dagrejs/dagre</strong>.</p>
        <p>tldraw ships under a SaaS license. v1 declines a paid plan;
           this build carries the required "Made with tldraw" attribution
           in this About panel and the project README.</p>
        <p>contract: <code>sha=6c069cad4c75882ee75d2cfa4c64edfedfff89e8</code></p>
        <button type="button" id="about-close">close</button>
      </div>
    </section>
  </main>

  <!-- ESM import map: react + tldraw + dagre served from esm.sh as a
       static bundle (no Rust-side build step). tldraw pinned to ^2.4 to
       guarantee createBindings API + stable arrow shape props. -->
  <script type="importmap">
  {
    "imports": {
      "react": "https://esm.sh/react@18.3.1",
      "react-dom": "https://esm.sh/react-dom@18.3.1",
      "react-dom/client": "https://esm.sh/react-dom@18.3.1/client",
      "tldraw": "https://esm.sh/tldraw@2.4.6?bundle",
      "@dagrejs/dagre": "https://esm.sh/@dagrejs/dagre@1.1.4?bundle"
    }
  }
  </script>

  <script type="module">
    import React from "react";
    import { createRoot } from "react-dom/client";
    import { Tldraw, createShapeId } from "tldraw";
    import * as dagreNS from "@dagrejs/dagre";

    var dagre = dagreNS.default || dagreNS;

    /* =====================================================================
       vauban tldraw bridge
       ---------------------------------------------------------------------
       no invented state. every visible shape derives from CanvasState (full
       seed via GET /api/canvas) or WatchEvent (live patches via SSE
       /api/canvas/watch). user gestures map 1:1 to contract Commands —
       inline label edit (double-click + Enter) → POST /api/canvas/apply_user_edit;
       drag-end on a node → debounced POST /api/canvas/pin.

       Arrows are bound to their endpoint shapes via tldraw's createBindings
       API so connections track shape moves.
       ===================================================================== */

    var body         = document.body;
    var statusEl     = document.getElementById("status");
    var bannerEl     = document.getElementById("banner");
    var pathLabel    = document.getElementById("path-label");
    var itemCountEl  = document.getElementById("item-count");
    var itemBadgeEl  = document.getElementById("item-count-badge");
    var itemListEl   = document.getElementById("item-list");
    var activityEl   = document.getElementById("activity-log");
    var schemaDetail = document.getElementById("schema-detail");
    var errorDetail  = document.getElementById("error-detail");
    var schemaRetry  = document.getElementById("schema-retry");
    var errorRetry   = document.getElementById("error-retry");
    var aboutToggle  = document.getElementById("about-toggle");
    var aboutClose   = document.getElementById("about-close");
    var layoutBtn    = document.getElementById("layout-btn");
    var fitBtn       = document.getElementById("fit-btn");
    var sidebarTog   = document.getElementById("sidebar-toggle");
    var tldrawHost   = document.getElementById("tldraw-host");

    var params = new URLSearchParams(window.location.search);
    var path   = params.get("path");

    // ----- live state (derived solely from server responses) -----
    var lastState      = null;   // last CanvasState seen
    var es             = null;   // current EventSource
    var reconnectTimer = null;
    var editor         = null;   // tldraw editor handle
    var pendingRender  = null;   // state queued before editor mounts
    var pinSidecar     = {};     // serverside pins keyed by item id (last-known)
    var localPositions = {};     // tldraw-side positions we currently have
    var pinDebouncers  = {};     // debounce timers for outgoing pin POSTs
    var inflightPins   = {};     // ids we just sent — ignore the echo
    var serverApplied  = {};     // pins we just received — don't echo back
    var suppressEdits  = false;  // suppress side-effect listeners while
                                 // applying server-driven changes

    /* =====================================================================
       activity log (sidebar)
       ===================================================================== */

    function logActivity(msg) {
      var ts = new Date().toLocaleTimeString();
      var row = document.createElement("div");
      row.className = "row";
      var s = document.createElement("span"); s.className = "ts";
      s.textContent = ts + " ";
      row.appendChild(s);
      row.appendChild(document.createTextNode(msg));
      activityEl.insertBefore(row, activityEl.firstChild);
      while (activityEl.children.length > 40) {
        activityEl.removeChild(activityEl.lastChild);
      }
    }

    /* =====================================================================
       helpers
       ===================================================================== */

    function setScreen(name) { body.setAttribute("data-screen", name); }
    function setStatus(text, state) {
      statusEl.textContent = text;
      statusEl.setAttribute("data-state", state);
    }
    function setDegraded(on) {
      body.setAttribute("data-degraded", on ? "true" : "false");
    }

    /* =====================================================================
       CanvasItem → tldraw shape mapping
       ===================================================================== */

    var SHAPE_PREFIX = "vauban-";
    function shapeIdFor(itemId) { return createShapeId(SHAPE_PREFIX + itemId); }
    function itemIdFromShape(sh) {
      return sh && sh.meta ? sh.meta.vauban_id : null;
    }

    var DEFAULT_W = 180;
    var DEFAULT_H = 80;

    function geoFor(style) {
      switch (style) {
        case "ellipse": return "ellipse";
        case "pill":    return "oval";
        case "diamond": return "diamond";
        case "cloud":   return "cloud";
        case "rect":    return "rectangle";
        default:        return "rectangle";
      }
    }

    function colorFor(owner, touchedFields) {
      if (touchedFields && touchedFields.indexOf("label") !== -1) {
        return "yellow";
      }
      if (owner && owner.owner === "user") { return "light-blue"; }
      return "violet";
    }

    /* =====================================================================
       layout: dagre over current items + pinned overrides
       --------------------------------------------------------------------- */
    function dagreLayout(items, opts) {
      var g = new dagre.graphlib.Graph();
      g.setGraph({
        rankdir: (opts && opts.rankdir) || "LR",
        nodesep: 60,
        ranksep: 120,
        marginx: 60,
        marginy: 60
      });
      g.setDefaultEdgeLabel(function () { return {}; });
      var byId = {};
      var nodeIds = [];
      for (var i = 0; i < items.length; i++) {
        var it = items[i];
        if (it.kind === "node") {
          nodeIds.push(it.id);
          g.setNode(it.id, { width: DEFAULT_W, height: DEFAULT_H });
        }
      }
      // edges contribute to layout direction
      for (var j = 0; j < items.length; j++) {
        var e = items[j];
        if (e.kind === "edge" &&
            nodeIds.indexOf(e.from) !== -1 &&
            nodeIds.indexOf(e.to)   !== -1) {
          g.setEdge(e.from, e.to);
        }
      }
      try { dagre.layout(g); } catch (_) { /* fall through to grid */ }
      for (var k = 0; k < nodeIds.length; k++) {
        var id = nodeIds[k];
        var n = g.node(id);
        if (!n) {
          // dagre dropped it — fall back to grid
          var col = k % 4;
          var row = Math.floor(k / 4);
          byId[id] = { x: 80 + col * 240, y: 80 + row * 140, w: DEFAULT_W, h: DEFAULT_H };
        } else {
          // dagre returns center coords; convert to top-left for tldraw
          byId[id] = {
            x: n.x - DEFAULT_W / 2,
            y: n.y - DEFAULT_H / 2,
            w: DEFAULT_W, h: DEFAULT_H
          };
        }
      }
      return byId;
    }

    function positionsFor(items, opts) {
      // Compose four sources of position truth, in priority order:
      //   1. live tldraw position (preserves user moves within session)
      //   2. server pin sidecar (preserves prior session moves + multi-watcher)
      //   3. dagre layout for every node
      //   4. fallback grid for anything still missing
      // opts.forceLayout=true skips (1) and (2) — used by the "layout" button.
      var byId = dagreLayout(items, opts);

      if (!opts || !opts.forceLayout) {
        // override with pinSidecar
        for (var pid in pinSidecar) {
          if (byId[pid]) {
            byId[pid].x = pinSidecar[pid].x;
            byId[pid].y = pinSidecar[pid].y;
          }
        }
        // override with live tldraw positions (most recent)
        if (editor) {
          for (var lid in localPositions) {
            if (byId[lid]) {
              byId[lid].x = localPositions[lid].x;
              byId[lid].y = localPositions[lid].y;
            }
          }
        }
      }
      return byId;
    }

    /* =====================================================================
       shape constructors
       ===================================================================== */

    function nodeShape(item, p, owner, touchedFields) {
      if (item.style === "sticky") {
        return {
          id: shapeIdFor(item.id),
          type: "note",
          x: p.x, y: p.y,
          props: {
            text: item.label,
            color: colorFor(owner, touchedFields)
          },
          meta: { vauban_id: item.id, vauban_kind: "node", vauban_style: "sticky" }
        };
      }
      return {
        id: shapeIdFor(item.id),
        type: "geo",
        x: p.x, y: p.y,
        props: {
          geo: geoFor(item.style),
          w: p.w, h: p.h,
          text: item.label,
          color: colorFor(owner, touchedFields),
          fill: "semi"
        },
        meta: {
          vauban_id: item.id,
          vauban_kind: "node",
          vauban_style: item.style || "rect"
        }
      };
    }

    function arrowDash(style) {
      switch (style) {
        case "dashed": return "dashed";
        case "dotted": return "dotted";
        default:       return "solid";
      }
    }

    function edgeShape(item) {
      var arrowEnd = "arrow";
      if (item.head === "none") { arrowEnd = "none"; }
      var arrowStart = item.head === "both" ? "arrow" : "none";
      // Bound arrows: the start/end coords here are placeholders. tldraw's
      // arrow binding system overrides them on every render once the
      // bindings are wired (createBindings call below).
      return {
        id: shapeIdFor(item.id),
        type: "arrow",
        x: 0, y: 0,
        props: {
          start: { x: 0, y: 0 },
          end:   { x: 100, y: 0 },
          dash:  arrowDash(item.style),
          arrowheadStart: arrowStart,
          arrowheadEnd:   arrowEnd,
          text:  item.label || "",
          color: "grey"
        },
        meta: {
          vauban_id: item.id,
          vauban_kind: "edge",
          vauban_from: item.from,
          vauban_to:   item.to
        }
      };
    }

    function annotationShape(item, pos) {
      var p = pos[item.target];
      if (!p) { return null; }
      return {
        id: shapeIdFor(item.id),
        type: "note",
        x: p.x + p.w / 2 - 100,
        y: p.y + p.h + 40,
        props: { text: item.text, color: "yellow" },
        meta: { vauban_id: item.id, vauban_kind: "annotation" }
      };
    }

    function labelShape(item, pos) {
      var p = pos[item.target];
      if (!p) { return null; }
      var dx = (item.offset && item.offset.dx) || 0;
      var dy = (item.offset && item.offset.dy) || 0;
      return {
        id: shapeIdFor(item.id),
        type: "text",
        x: p.x + dx,
        y: p.y + p.h + 4 + dy,
        props: { text: item.text, color: "grey" },
        meta: { vauban_id: item.id, vauban_kind: "label" }
      };
    }

    function buildShapes(state, opts) {
      var items   = (state && state.items)   || [];
      var owners  = (state && state.owner_map) || {};
      var touched = (state && state.touched)   || {};
      var pos     = positionsFor(items, opts);
      var shapes  = [];
      var bindings = [];
      for (var i = 0; i < items.length; i++) {
        var it = items[i];
        var s = null;
        if (it.kind === "node") {
          s = nodeShape(it, pos[it.id], owners[it.id], (touched[it.id] || []));
        } else if (it.kind === "edge") {
          s = edgeShape(it);
          if (s) {
            // arrow bindings — only wire if both endpoints exist as nodes
            var fromIsNode = !!pos[it.from];
            var toIsNode   = !!pos[it.to];
            if (fromIsNode) {
              bindings.push({
                fromId: s.id,
                toId:   shapeIdFor(it.from),
                type:   "arrow",
                props: {
                  terminal: "start",
                  normalizedAnchor: { x: 0.5, y: 0.5 },
                  isPrecise: false,
                  isExact:   false
                }
              });
            }
            if (toIsNode) {
              bindings.push({
                fromId: s.id,
                toId:   shapeIdFor(it.to),
                type:   "arrow",
                props: {
                  terminal: "end",
                  normalizedAnchor: { x: 0.5, y: 0.5 },
                  isPrecise: false,
                  isExact:   false
                }
              });
            }
          }
        } else if (it.kind === "annotation") {
          s = annotationShape(it, pos);
        } else if (it.kind === "label") {
          s = labelShape(it, pos);
        }
        if (s) { shapes.push(s); }
      }
      return { shapes: shapes, bindings: bindings, positions: pos };
    }

    /* =====================================================================
       sidebar: items list + ownership pills
       ===================================================================== */

    function renderSidebar(state) {
      var items   = (state && state.items)   || [];
      var owners  = (state && state.owner_map) || {};
      var touched = (state && state.touched)   || {};

      itemBadgeEl.textContent = items.length;
      itemListEl.innerHTML = "";

      if (!items.length) {
        var hint = document.createElement("div");
        hint.className = "empty-hint";
        hint.textContent = "no items yet — agent emits + your edits will land here.";
        itemListEl.appendChild(hint);
        return;
      }

      for (var i = 0; i < items.length; i++) {
        var it = items[i];
        var row = document.createElement("div");
        row.className = "item";
        var fields = touched[it.id] || [];
        if (fields.length) { row.classList.add("touched"); }
        row.setAttribute("data-id", it.id);

        var owner = owners[it.id];
        var pill = document.createElement("span");
        pill.className = "pill " + (owner && owner.owner === "user" ? "user" : "agent");
        pill.textContent = it.kind;
        row.appendChild(pill);

        var labelEl = document.createElement("span");
        labelEl.className = "label";
        var labelText = "";
        if (it.kind === "node" || it.kind === "group") { labelText = it.label || it.id; }
        else if (it.kind === "edge") { labelText = (it.from || "?") + " → " + (it.to || "?"); }
        else if (it.kind === "annotation" || it.kind === "label") {
          labelText = (it.text || "").slice(0, 60);
        }
        labelEl.textContent = labelText || it.id;
        row.appendChild(labelEl);

        row.addEventListener("click", function (id) {
          return function () {
            if (!editor) { return; }
            try {
              var sid = shapeIdFor(id);
              var sh = editor.getShape(sid);
              if (sh) {
                editor.setSelectedShapes([sid]);
                editor.zoomToBounds(editor.getShapePageBounds(sid), { animation: { duration: 200 } });
              }
            } catch (_) {}
          };
        }(it.id));

        itemListEl.appendChild(row);
      }
    }

    /* =====================================================================
       render: drive tldraw editor from CanvasState (idempotent + diff-aware)
       ===================================================================== */

    function render(state, opts) {
      lastState = state;
      var items = (state && state.items) || [];
      itemCountEl.textContent = items.length + " items";
      renderSidebar(state);

      if (!editor) {
        // editor still mounting — queue the latest state.
        pendingRender = { state: state, opts: opts };
        return;
      }

      var built = buildShapes(state, opts);
      var desired = built.shapes;
      var desiredById = {};
      for (var i = 0; i < desired.length; i++) {
        desiredById[desired[i].id] = desired[i];
      }

      // diff against current vauban-tagged shapes
      var current = editor.getCurrentPageShapes();
      var toUpdate = [];
      var toDelete = [];
      var seen = {};
      var forcing = !!(opts && opts.forceLayout);
      for (var k = 0; k < current.length; k++) {
        var sh = current[k];
        if (!sh.meta || !sh.meta.vauban_id) { continue; }
        if (desiredById[sh.id]) {
          // Default: only push props (label / colour / geo) for existing
          // node shapes — DON'T overwrite x/y so user moves stick. With
          // opts.forceLayout=true (the "layout" button), push the full
          // shape so dagre repositions every node. Arrows are always
          // full-replace because bindings drive geometry.
          var d = desiredById[sh.id];
          if (!forcing && (sh.type === "geo" || sh.type === "note" || sh.type === "text")) {
            toUpdate.push({
              id: d.id, type: d.type, props: d.props, meta: d.meta
            });
          } else {
            toUpdate.push(d);
          }
          seen[sh.id] = true;
        } else {
          toDelete.push(sh.id);
        }
      }
      var toCreate = [];
      for (var j = 0; j < desired.length; j++) {
        if (!seen[desired[j].id]) { toCreate.push(desired[j]); }
      }

      suppressEdits = true;
      try {
        if (toDelete.length) { editor.deleteShapes(toDelete); }
        if (toCreate.length) { editor.createShapes(toCreate); }
        if (toUpdate.length) { editor.updateShapes(toUpdate); }

        // Wire bindings: delete existing vauban arrow bindings + recreate.
        // Cheap because there are typically a handful of edges; the explicit
        // re-wire avoids stale bindings outliving renamed edges.
        try {
          if (typeof editor.getBindingsFromShape === "function" &&
              typeof editor.createBindings === "function") {
            // collect all arrow shape ids
            var arrowIds = [];
            for (var ai = 0; ai < desired.length; ai++) {
              if (desired[ai].type === "arrow") { arrowIds.push(desired[ai].id); }
            }
            // delete any existing bindings on those arrows
            var staleBindings = [];
            for (var bi = 0; bi < arrowIds.length; bi++) {
              var bs = editor.getBindingsFromShape(arrowIds[bi], "arrow");
              if (bs && bs.length) {
                for (var bj = 0; bj < bs.length; bj++) {
                  staleBindings.push(bs[bj].id);
                }
              }
            }
            if (staleBindings.length && typeof editor.deleteBindings === "function") {
              editor.deleteBindings(staleBindings);
            }
            if (built.bindings.length) {
              editor.createBindings(built.bindings);
            }
          }
        } catch (e) {
          // bindings API drift — survive without it (arrows fall back to
          // their absolute coords). Not a hard error; log + carry on.
          logActivity("binding rewire skipped: " + (e && e.message ? e.message : "?"));
        }
      } catch (e) {
        // tldraw store rejected a shape — surface as soft error so the
        // user sees something is off without a hard crash.
        setStatus("render error", "error");
        logActivity("render error: " + (e && e.message ? e.message : "?"));
      } finally {
        suppressEdits = false;
      }

      // Snapshot positions so subsequent renders preserve them.
      var pos = built.positions;
      for (var pid in pos) { localPositions[pid] = { x: pos[pid].x, y: pos[pid].y }; }
    }

    /* =====================================================================
       gestures → ApplyUserEdit (label rename) / PinItem (drag)
       ===================================================================== */

    function postLabelEdit(itemId, nextLabel) {
      if (!path) { return; }
      var body = JSON.stringify({
        canvas_path: path,
        edit: {
          item_id: itemId,
          field: "label",
          value: nextLabel,
          owner: "user"
        }
      });
      logActivity("rename " + itemId + " → \"" + nextLabel + "\"");
      fetch("/api/canvas/apply_user_edit", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: body
      }).then(function (res) {
        if (!res.ok) {
          setStatus("edit failed (http " + res.status + ")", "error");
        }
      }).catch(function () {
        setStatus("edit failed (network)", "error");
      });
    }

    function postPin(itemId, x, y) {
      if (!path) { return; }
      // mark in-flight so we ignore the SSE echo
      inflightPins[itemId] = { x: x, y: y, t: Date.now() };
      var body = JSON.stringify({
        canvas_path: path,
        item_id: itemId,
        x: x, y: y
      });
      fetch("/api/canvas/pin", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: body
      }).then(function (res) {
        if (!res.ok) {
          // if endpoint is missing on an older server, soft-degrade — pins
          // still work in-session, just won't persist.
          if (res.status === 404) {
            logActivity("pin endpoint unavailable — moves not persisted");
            return;
          }
          setStatus("pin failed (http " + res.status + ")", "error");
        }
      }).catch(function () {
        // network drop — leave in-flight; SSE reconnect will reseed.
      });
    }

    function debouncePin(itemId, x, y) {
      if (pinDebouncers[itemId]) { clearTimeout(pinDebouncers[itemId]); }
      pinDebouncers[itemId] = setTimeout(function () {
        delete pinDebouncers[itemId];
        postPin(itemId, x, y);
      }, 220);
    }

    /* =====================================================================
       SSE: WatchCanvas subscription
       ===================================================================== */

    function connect() {
      if (!path) { return; }
      if (es) { try { es.close(); } catch (_) {} es = null; }
      var url = "/api/canvas/watch?path=" + encodeURIComponent(path);
      es = new EventSource(url);
      es.addEventListener("open", function () {
        setDegraded(false);
        setStatus("live", "success");
      });
      es.addEventListener("message", function (ev) {
        var data;
        try { data = JSON.parse(ev.data); } catch (_) { return; }
        if (!data || !data.kind) { return; }
        if (data.kind === "snapshot") {
          render(data.state);
          setScreen("canvas");
          setStatus("live", "success");
          setDegraded(false);
        } else if (data.kind === "patch") {
          applyPatch(data.ops || []);
          setStatus("live", "success");
          setDegraded(false);
        }
      });
      es.addEventListener("error", function () {
        setDegraded(true);
        setStatus("disconnected", "degraded");
        try { es.close(); } catch (_) {}
        es = null;
        if (reconnectTimer) { clearTimeout(reconnectTimer); }
        reconnectTimer = setTimeout(connect, 1500);
      });
    }

    /* =====================================================================
       patch application: derives entirely from PatchOp shapes
       ===================================================================== */

    function applyPin(id, x, y) {
      pinSidecar[id] = { x: x, y: y };
      // ignore our own echo
      var inflight = inflightPins[id];
      if (inflight && Math.abs(inflight.x - x) < 0.5 && Math.abs(inflight.y - y) < 0.5) {
        delete inflightPins[id];
        return;
      }
      // remote pin (or older session pin) — reposition the live tldraw shape
      if (!editor) { return; }
      var sid = shapeIdFor(id);
      var sh = editor.getShape(sid);
      if (!sh) { return; }
      // Mark as just-arrived-from-server so the store listener does not
      // echo the same coords back as a pin POST. The window is generous
      // enough to outlast the debounce timer below.
      serverApplied[id] = { x: x, y: y, t: Date.now() };
      suppressEdits = true;
      try {
        editor.updateShapes([{ id: sid, type: sh.type, x: x, y: y }]);
        localPositions[id] = { x: x, y: y };
        logActivity("pin " + id + " (" + Math.round(x) + ", " + Math.round(y) + ")");
      } catch (_) {} finally { suppressEdits = false; }
    }

    function applyPatch(ops) {
      if (!lastState) { return; }
      var items   = lastState.items.slice();
      var owners  = Object.assign({}, lastState.owner_map || {});
      var touched = Object.assign({}, lastState.touched   || {});
      var dirty = false;
      for (var i = 0; i < ops.length; i++) {
        var op = ops[i];
        if (op.op === "upsert") {
          var found = false;
          for (var j = 0; j < items.length; j++) {
            if (items[j].id === op.item.id) { items[j] = op.item; found = true; break; }
          }
          if (!found) { items.push(op.item); }
          if (op.owner) { owners[op.item.id] = op.owner; }
          dirty = true;
          logActivity((found ? "update " : "add ") + op.item.kind + " " + op.item.id);
        } else if (op.op === "delete") {
          for (var k = items.length - 1; k >= 0; k--) {
            if (items[k].id === op.id) { items.splice(k, 1); }
          }
          delete owners[op.id];
          delete touched[op.id];
          delete pinSidecar[op.id];
          delete localPositions[op.id];
          dirty = true;
          logActivity("delete " + op.id);
        } else if (op.op === "touch") {
          var fields = (touched[op.id] || []).slice();
          if (fields.indexOf(op.field) === -1) { fields.push(op.field); }
          touched[op.id] = fields;
          dirty = true;
        } else if (op.op === "pin") {
          applyPin(op.id, op.x, op.y);
        }
      }
      if (dirty) {
        render({ items: items, owner_map: owners, touched: touched });
      }
    }

    /* =====================================================================
       bootstrap
       ===================================================================== */

    function showError(msg) {
      errorDetail.textContent = msg;
      setScreen("error");
      setStatus("error", "error");
    }
    function showSchema(msg) {
      schemaDetail.textContent = msg;
      setScreen("schema");
      setStatus("schema mismatch", "error");
    }

    function loadInitial() {
      if (!path) {
        pathLabel.textContent = "(scratch — no file)";
        setScreen("empty");
        setStatus("idle", "empty");
        return;
      }
      pathLabel.textContent = path;
      setScreen("loading");
      setStatus("loading…", "loading");

      fetch("/api/canvas?path=" + encodeURIComponent(path))
        .then(function (res) {
          if (res.status === 409) {
            return res.json().catch(function () { return {}; }).then(function (body) {
              var detail = "incompatible";
              var canvas = body && (body.Canvas || body.canvas);
              if (canvas && canvas.kind === "schema_mismatch") {
                detail = "expected schema " + canvas.expected +
                         ", got " + canvas.found;
              }
              showSchema(detail);
              return null;
            });
          }
          if (!res.ok) {
            showError("canvas load failed: http " + res.status);
            return null;
          }
          return res.json();
        })
        .then(function (state) {
          if (state === null) { return; }
          // seed pinSidecar from any pins the server returned via the
          // CanvasState shape; current contract doesn't ship pins inline,
          // so this is forward-compat. Real pins arrive via SSE Pin op.
          render(state);
          setScreen("canvas");
          if (state.items && state.items.length === 0) {
            setStatus("empty", "empty");
          } else {
            setStatus("live", "success");
          }
          connect();
        })
        .catch(function (e) {
          showError("canvas load failed: " + (e && e.message ? e.message : "network"));
        });
    }

    /* =====================================================================
       gesture wiring (idempotent)
       ===================================================================== */

    bannerEl.addEventListener("click", function () { connect(); });
    bannerEl.addEventListener("keydown", function (ev) {
      if (ev.key === "Enter" || ev.key === " ") {
        ev.preventDefault();
        connect();
      }
    });
    schemaRetry.addEventListener("click", loadInitial);
    errorRetry .addEventListener("click", loadInitial);
    aboutToggle.addEventListener("click", function () {
      body.setAttribute("data-about", "open");
    });
    aboutClose.addEventListener("click", function () {
      body.setAttribute("data-about", "closed");
    });
    layoutBtn.addEventListener("click", function () {
      if (!lastState || !editor) { return; }
      // wipe local positions so positionsFor falls back to dagre
      localPositions = {};
      pinSidecar = {};   // also clear server pins for the relayout pass
      render(lastState, { forceLayout: true });
      try { editor.zoomToFit({ animation: { duration: 200 } }); } catch (_) {}
      logActivity("re-laid out");
      // PERSIST the new layout: send a pin per node so this becomes the
      // saved layout server-side.
      if (path) {
        for (var id in localPositions) {
          var p = localPositions[id];
          debouncePin(id, p.x, p.y);
        }
      }
    });
    fitBtn.addEventListener("click", function () {
      if (!editor) { return; }
      try { editor.zoomToFit({ animation: { duration: 200 } }); } catch (_) {}
    });
    sidebarTog.addEventListener("click", function () {
      var open = body.getAttribute("data-sidebar") !== "closed";
      body.setAttribute("data-sidebar", open ? "closed" : "open");
    });

    /* =====================================================================
       store side-effects: detect user moves + label edits
       ===================================================================== */

    function installStoreListener(ed) {
      if (typeof ed.store.listen !== "function") { return; }
      ed.store.listen(function (entry) {
        // Only react to direct user edits — not server-driven render passes.
        if (suppressEdits) { return; }
        if (entry.source !== "user") { return; }
        var changes = entry.changes || {};

        // updated shapes — track moves + text edits
        var updated = changes.updated || {};
        for (var key in updated) {
          var pair = updated[key];
          if (!pair || pair.length < 2) { continue; }
          var prev = pair[0], next = pair[1];
          if (!next || !next.meta || !next.meta.vauban_id) { continue; }
          if (next.typeName !== "shape") { continue; }
          var vid = next.meta.vauban_id;

          // position change → debounce pin
          if (prev && (prev.x !== next.x || prev.y !== next.y)) {
            localPositions[vid] = { x: next.x, y: next.y };
            if (next.meta.vauban_kind === "node") {
              // Skip if this matches a pin we just received from the server
              // — that's an echo, not a new user move.
              var sa = serverApplied[vid];
              var fromServer = sa &&
                Math.abs(sa.x - next.x) < 0.5 &&
                Math.abs(sa.y - next.y) < 0.5 &&
                (Date.now() - sa.t) < 1500;
              if (!fromServer) {
                debouncePin(vid, next.x, next.y);
              }
            }
          }
          // label/text change → ApplyUserEdit (only for nodes; edges/labels
          // round-trip through different fields, deferred for v1)
          if (next.meta.vauban_kind === "node" &&
              prev && prev.props && next.props &&
              typeof prev.props.text === "string" &&
              typeof next.props.text === "string" &&
              prev.props.text !== next.props.text) {
            postLabelEdit(vid, next.props.text);
          }
        }
      }, { source: "user", scope: "all" });
    }

    /* =====================================================================
       mount tldraw + expose dev hooks
       ===================================================================== */

    function MountTldraw() {
      return React.createElement(Tldraw, {
        inferDarkMode: true,
        onMount: function (ed) {
          editor = ed;
          installStoreListener(ed);
          if (pendingRender) {
            var s = pendingRender;
            pendingRender = null;
            render(s.state, s.opts);
            // first paint — fit viewport
            setTimeout(function () {
              try { editor.zoomToFit({ animation: { duration: 250 } }); } catch (_) {}
            }, 60);
          }
        }
      });
    }

    var root = createRoot(tldrawHost);
    root.render(React.createElement(MountTldraw));

    window.__vauban = {
      render: render,
      applyPatch: applyPatch,
      reload: loadInitial,
      reconnect: connect,
      relayout: function () { layoutBtn.click(); },
      get state() { return lastState; },
      get editor() { return editor; },
      get pins() { return pinSidecar; }
    };

    loadInitial();
  </script>
</body>
</html>
"##;
