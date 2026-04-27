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
//! step.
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
//!   - double-click in tldraw  → `POST /api/canvas/apply_user_edit`
//!     on the selected vauban shape's label (Command::ApplyUserEdit)
//!   - "retry" buttons          → re-runs `GET /api/canvas`
//!   - reconnect banner click   → re-opens EventSource
//!
//! No invented state. Every visible field comes from `CanvasState` or
//! `WatchEvent`. No business logic. Label edits round-trip through
//! `ApplyUserEdit`; the next SSE patch is the source of truth.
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
//!   annotation       → note (yellow sticky), labelled with text
//!   label            → text shape, anchored offset from target
//!   group            → frame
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
    :root { color-scheme: dark; }
    * { box-sizing: border-box; }
    body {
      background: #0f0f10; color: #e4e4e7; margin: 0;
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      display: flex; flex-direction: column;
      height: 100vh; overflow: hidden;
    }
    header {
      padding: 8px 14px; border-bottom: 1px solid #27272a;
      font-size: 13px; color: #a1a1aa;
      display: flex; align-items: center; justify-content: space-between;
      flex: 0 0 auto;
    }
    header .title { font-weight: 600; color: #d4d4d8; }
    header .path { color: #71717a; font-size: 12px; margin-left: 8px; }
    header .right { display: flex; align-items: center; gap: 8px; }

    #status {
      font-size: 11px; color: #71717a;
      background: #18181b; padding: 4px 10px; border-radius: 4px;
      border: 1px solid #27272a;
    }
    #status[data-state="success"]  { color: #86efac; border-color: #14532d; }
    #status[data-state="degraded"] { color: #fde68a; border-color: #78350f; }
    #status[data-state="error"]    { color: #fca5a5; border-color: #7f1d1d; }
    #status[data-state="loading"]  { color: #93c5fd; border-color: #1e3a8a; }
    #status[data-state="empty"]    { color: #a1a1aa; }

    #about-toggle {
      background: #18181b; color: #a1a1aa; border: 1px solid #27272a;
      border-radius: 4px; padding: 4px 8px; font-size: 11px;
      cursor: pointer; font-family: inherit;
    }
    #about-toggle:hover { color: #d4d4d8; border-color: #52525b; }
    #about-toggle:focus { outline: 2px solid #93c5fd; outline-offset: 2px; }

    #banner {
      display: none;
      padding: 8px 14px; background: #422006; color: #fde68a;
      font-size: 12px;
      border-bottom: 1px solid #78350f;
      cursor: pointer;
    }
    body[data-degraded="true"] #banner { display: block; }
    #banner:focus { outline: 2px solid #fde68a; outline-offset: -2px; }

    main { flex: 1; position: relative; overflow: hidden; }

    /* ----- screen: canvas (tldraw embed) -----
       canvas-screen stays display:block from page load so tldraw can
       lay out into a real viewport. loading / empty / schema / error
       overlays are absolutely positioned and cover it when active. */
    #canvas-screen { display: block; width: 100%; height: 100%; }
    #tldraw-host {
      width: 100%; height: 100%; position: relative;
      background: #0f0f10;
    }
    /* tldraw forces light by default; nudge to dark and let it settle */
    #tldraw-host .tl-background { background-color: #0f0f10 !important; }

    /* ----- screen: empty / schema / error / loading ----- */
    #empty-screen, #schema-screen, #error-screen, #loading-screen {
      display: none;
      position: absolute; inset: 0;
      flex-direction: column; align-items: center; justify-content: center;
      padding: 24px; text-align: center;
    }
    body[data-screen="empty"]   #empty-screen,
    body[data-screen="schema"]  #schema-screen,
    body[data-screen="error"]   #error-screen,
    body[data-screen="loading"] #loading-screen { display: flex; }

    .panel {
      max-width: 480px;
      background: #18181b; border: 1px solid #27272a; border-radius: 8px;
      padding: 24px;
    }
    .panel h2 { margin: 0 0 8px 0; font-size: 16px; color: #d4d4d8; font-weight: 600; }
    .panel p  { margin: 0 0 12px 0; font-size: 13px; color: #a1a1aa; line-height: 1.5; }
    .panel code {
      display: block;
      background: #0f0f10; border: 1px solid #27272a; border-radius: 4px;
      padding: 8px 10px; font-size: 12px; color: #93c5fd;
      margin: 8px 0; word-break: break-all;
    }
    .panel button {
      background: #18181b; color: #e4e4e7; border: 1px solid #52525b;
      border-radius: 4px; padding: 6px 14px; font-size: 12px;
      cursor: pointer; font-family: inherit;
    }
    .panel button:hover  { border-color: #93c5fd; color: #93c5fd; }
    .panel button:focus  { outline: 2px solid #93c5fd; outline-offset: 2px; }

    #schema-screen .panel  { border-color: #7f1d1d; }
    #schema-screen .panel h2 { color: #fca5a5; }
    #error-screen  .panel  { border-color: #7f1d1d; }
    #error-screen  .panel h2 { color: #fca5a5; }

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
  </style>
</head>
<body data-screen="loading" data-degraded="false" data-about="closed" data-engine="tldraw">
  <header>
    <div>
      <span class="title">vauban — canvas</span>
      <span class="path" id="path-label" aria-label="current canvas path"></span>
    </div>
    <div class="right">
      <button type="button"
              id="about-toggle"
              aria-label="about vauban — engine + license attribution">about</button>
      <span id="status"
            role="status"
            aria-live="polite"
            data-state="loading">connecting…</span>
    </div>
  </header>

  <div id="banner"
       role="alert"
       tabindex="0"
       aria-label="file-watch reconnecting; click to retry now">
    file-watch disconnected — retrying… (click to retry now)
  </div>

  <main>
    <!-- screen: loading -->
    <section id="loading-screen" aria-label="loading canvas">
      <div class="panel">
        <h2>loading…</h2>
        <p>fetching canvas state.</p>
      </div>
    </section>

    <!-- screen: canvas (default once data lands) -->
    <section id="canvas-screen" aria-label="canvas">
      <div id="tldraw-host"
           data-engine="tldraw"
           role="application"
           aria-label="tldraw canvas — vauban shapes; double-click a shape to rename"></div>
      <span class="sr-only" id="item-count" aria-live="polite"></span>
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

    <!-- about overlay: engine + license attribution -->
    <section id="about-screen" aria-label="about vauban">
      <div class="panel">
        <h2>vauban — canvas</h2>
        <p>engine: <strong>tldraw</strong> via ES module imports.</p>
        <p>tldraw ships under a SaaS license. v1 declines a paid plan;
           this build carries the required "Made with tldraw" attribution
           in this About panel and the project README.</p>
        <p>contract: <code>sha=6c069cad4c75882ee75d2cfa4c64edfedfff89e8</code></p>
        <button type="button" id="about-close">close</button>
      </div>
    </section>
  </main>

  <!-- ESM import map: react + tldraw served from esm.sh as a static
       bundle (no Rust-side build step). -->
  <script type="importmap">
  {
    "imports": {
      "react": "https://esm.sh/react@18.3.1",
      "react-dom": "https://esm.sh/react-dom@18.3.1",
      "react-dom/client": "https://esm.sh/react-dom@18.3.1/client",
      "tldraw": "https://esm.sh/tldraw@2?bundle"
    }
  }
  </script>

  <script type="module">
    import React from "react";
    import { createRoot } from "react-dom/client";
    import { Tldraw, createShapeId } from "tldraw";

    /* =====================================================================
       vauban tldraw bridge
       ---------------------------------------------------------------------
       no invented state. every visible shape derives from CanvasState (full
       seed via GET /api/canvas) or WatchEvent (live patches via SSE
       /api/canvas/watch). user gestures map 1:1 to contract Commands —
       label rename via dblclick → POST /api/canvas/apply_user_edit.
       ===================================================================== */

    var body         = document.body;
    var statusEl     = document.getElementById("status");
    var bannerEl     = document.getElementById("banner");
    var pathLabel    = document.getElementById("path-label");
    var itemCountEl  = document.getElementById("item-count");
    var schemaDetail = document.getElementById("schema-detail");
    var errorDetail  = document.getElementById("error-detail");
    var schemaRetry  = document.getElementById("schema-retry");
    var errorRetry   = document.getElementById("error-retry");
    var aboutToggle  = document.getElementById("about-toggle");
    var aboutClose   = document.getElementById("about-close");
    var tldrawHost   = document.getElementById("tldraw-host");

    var params = new URLSearchParams(window.location.search);
    var path   = params.get("path");

    // ----- live state (derived solely from server responses) -----
    var lastState      = null;   // last CanvasState seen
    var es             = null;   // current EventSource
    var reconnectTimer = null;
    var editor         = null;   // tldraw editor handle
    var pendingRender  = null;   // state queued before editor mounts

    // ----- screen / status helpers -----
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

    // Deterministic grid layout. Agent emits carry no coords; SPEC's
    // Pin op (layout sidecar) is not yet wired to the GUI write path —
    // future Pin patches via SSE land here unchanged.
    function layoutFor(items) {
      var byId = {};
      var nodeIds = [];
      for (var i = 0; i < items.length; i++) {
        if (items[i].kind === "node") { nodeIds.push(items[i].id); }
      }
      var cols = Math.max(1, Math.ceil(Math.sqrt(nodeIds.length || 1)));
      var cellW = 240, cellH = 140;
      var startX = 80, startY = 80;
      for (var j = 0; j < nodeIds.length; j++) {
        var col = j % cols;
        var row = Math.floor(j / cols);
        byId[nodeIds[j]] = {
          x: startX + col * cellW,
          y: startY + row * cellH,
          w: 160, h: 80
        };
      }
      return byId;
    }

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
      return "grey";
    }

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
          meta: { vauban_id: item.id, vauban_kind: "node" }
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
        meta: { vauban_id: item.id, vauban_kind: "node" }
      };
    }

    function arrowDash(style) {
      switch (style) {
        case "dashed": return "dashed";
        case "dotted": return "dotted";
        default:       return "solid";
      }
    }

    function edgeShape(item, pos) {
      var a = pos[item.from], b = pos[item.to];
      if (!a || !b) { return null; }
      var ax = a.x + a.w / 2, ay = a.y + a.h / 2;
      var bx = b.x + b.w / 2, by = b.y + b.h / 2;
      var arrowEnd = "arrow";
      if (item.head === "none") { arrowEnd = "none"; }
      var arrowStart = item.head === "both" ? "arrow" : "none";
      return {
        id: shapeIdFor(item.id),
        type: "arrow",
        x: 0, y: 0,
        props: {
          start: { x: ax, y: ay },
          end:   { x: bx, y: by },
          dash:  arrowDash(item.style),
          arrowheadStart: arrowStart,
          arrowheadEnd:   arrowEnd,
          text:  item.label || ""
        },
        meta: { vauban_id: item.id, vauban_kind: "edge" }
      };
    }

    function annotationShape(item, pos) {
      var p = pos[item.target];
      if (!p) { return null; }
      // Drop annotation below the row to avoid colliding with the
      // next grid neighbour. Pin op (future) overrides via SSE.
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

    function buildShapes(state) {
      var items   = (state && state.items)   || [];
      var owners  = (state && state.owner_map) || {};
      var touched = (state && state.touched)   || {};
      var pos     = layoutFor(items);
      var shapes  = [];
      for (var i = 0; i < items.length; i++) {
        var it = items[i];
        var s = null;
        if (it.kind === "node") {
          s = nodeShape(it, pos[it.id], owners[it.id], (touched[it.id] || []));
        } else if (it.kind === "edge") {
          s = edgeShape(it, pos);
        } else if (it.kind === "annotation") {
          s = annotationShape(it, pos);
        } else if (it.kind === "label") {
          s = labelShape(it, pos);
        }
        if (s) { shapes.push(s); }
      }
      return shapes;
    }

    /* =====================================================================
       render: drive tldraw editor from CanvasState (idempotent)
       ===================================================================== */

    function render(state) {
      lastState = state;
      var items = (state && state.items) || [];
      itemCountEl.textContent = items.length + " items";

      if (!editor) {
        // editor still mounting — queue the latest state.
        pendingRender = state;
        return;
      }

      var desired = buildShapes(state);
      var desiredById = {};
      for (var i = 0; i < desired.length; i++) {
        desiredById[desired[i].id] = desired[i];
      }

      // diff against current vauban-tagged shapes
      var current = editor.getCurrentPageShapes();
      var toUpdate = [];
      var toDelete = [];
      var seen = {};
      for (var k = 0; k < current.length; k++) {
        var sh = current[k];
        if (!sh.meta || !sh.meta.vauban_id) { continue; }
        if (desiredById[sh.id]) {
          toUpdate.push(desiredById[sh.id]);
          seen[sh.id] = true;
        } else {
          toDelete.push(sh.id);
        }
      }
      var toCreate = [];
      for (var j = 0; j < desired.length; j++) {
        if (!seen[desired[j].id]) { toCreate.push(desired[j]); }
      }

      try {
        if (toDelete.length) { editor.deleteShapes(toDelete); }
        if (toCreate.length) { editor.createShapes(toCreate); }
        if (toUpdate.length) { editor.updateShapes(toUpdate); }
      } catch (e) {
        // tldraw store rejected a shape (e.g. schema drift) — surface
        // as soft error so the user sees something is off without a
        // hard crash.
        setStatus("render error", "error");
      }
    }

    /* =====================================================================
       gestures → ApplyUserEdit
       ===================================================================== */

    function selectedVaubanItemId() {
      if (!editor) { return null; }
      var ids = editor.getSelectedShapeIds();
      if (!ids.length) { return null; }
      var sh = editor.getShape(ids[0]);
      return sh && sh.meta ? sh.meta.vauban_id : null;
    }

    function selectedNodeLabel() {
      if (!editor) { return null; }
      var ids = editor.getSelectedShapeIds();
      if (!ids.length) { return null; }
      var sh = editor.getShape(ids[0]);
      if (!sh || !sh.meta || sh.meta.vauban_kind !== "node") { return null; }
      return sh.props && typeof sh.props.text === "string" ? sh.props.text : "";
    }

    function promptLabelEdit() {
      if (!path) { return; }                  // scratch has no apply target
      var itemId = selectedVaubanItemId();
      if (!itemId) { return; }
      var current = selectedNodeLabel();
      if (current === null) { return; }       // not a node
      var next = window.prompt("rename node " + itemId, current);
      if (next === null || next === current) { return; }
      var body = JSON.stringify({
        canvas_path: path,
        edit: {
          item_id: itemId,
          field: "label",
          value: next,
          owner: "user"
        }
      });
      fetch("/api/canvas/apply_user_edit", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: body
      }).then(function (res) {
        if (!res.ok) {
          setStatus("edit failed (http " + res.status + ")", "error");
        }
        // success path: SSE patch will re-render. No client-side mutation.
      }).catch(function () {
        setStatus("edit failed (network)", "error");
      });
    }

    // dblclick anywhere in the tldraw host → rename whatever vauban shape
    // is currently selected. tldraw still owns its own pointer events;
    // this listener fires on the bubble after tldraw's internal handlers.
    tldrawHost.addEventListener("dblclick", function () {
      promptLabelEdit();
    });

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

    function applyPatch(ops) {
      if (!lastState) { return; }
      var items   = lastState.items.slice();
      var owners  = Object.assign({}, lastState.owner_map || {});
      var touched = Object.assign({}, lastState.touched   || {});
      for (var i = 0; i < ops.length; i++) {
        var op = ops[i];
        if (op.op === "upsert") {
          var found = false;
          for (var j = 0; j < items.length; j++) {
            if (items[j].id === op.item.id) { items[j] = op.item; found = true; break; }
          }
          if (!found) { items.push(op.item); }
          if (op.owner) { owners[op.item.id] = op.owner; }
        } else if (op.op === "delete") {
          for (var k = items.length - 1; k >= 0; k--) {
            if (items[k].id === op.id) { items.splice(k, 1); }
          }
          delete owners[op.id];
          delete touched[op.id];
        } else if (op.op === "touch") {
          var fields = (touched[op.id] || []).slice();
          if (fields.indexOf(op.field) === -1) { fields.push(op.field); }
          touched[op.id] = fields;
        }
        // Pin op: layout-only. tldraw ignores until pins are wired.
      }
      render({ items: items, owner_map: owners, touched: touched });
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
              // contract Error serde shape: { "Canvas": { "kind": "schema_mismatch", "expected": N, "found": M } }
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

    /* =====================================================================
       mount tldraw + expose dev hooks
       ===================================================================== */

    function MountTldraw() {
      return React.createElement(Tldraw, {
        inferDarkMode: true,
        onMount: function (ed) {
          editor = ed;
          // window.__vauban.editor is a getter — no need to assign.
          if (pendingRender) {
            var s = pendingRender;
            pendingRender = null;
            render(s);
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
      get state() { return lastState; },
      get editor() { return editor; }
    };

    loadInitial();
  </script>
</body>
</html>
"##;
