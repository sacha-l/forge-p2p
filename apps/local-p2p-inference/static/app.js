// local-p2p-inference app panel.
//
// Polls /api/inference/status and renders one of two views:
//   main   — pool status, prompt workspace, streaming output, session history
//   helper — "lending compute" status for a machine running the RPC worker
//
// Peers, dialing, node identity, the mesh graph and the event log all live in
// the forge-ui chrome around this iframe; this panel does not duplicate them.

(() => {
  "use strict";

  const $ = (id) => document.getElementById(id);
  const POLL_MS = 1000;

  const PRESETS = {
    free: { label: "Ask", system: "", wrap: (t) => t },
    summarise: {
      label: "Summarise",
      system: "You are a careful assistant. Be concise and do not invent facts.",
      wrap: (t) => `Summarise the following text in 3 to 5 bullet points:\n\n${t}`,
    },
    plain: {
      label: "Plain",
      system: "You are a careful assistant. Keep every fact; change only the wording.",
      wrap: (t) => `Rewrite the following in plain language that a non-expert can understand:\n\n${t}`,
    },
    extract: {
      label: "Key points",
      system: "You are a careful assistant. Only list what the text actually says.",
      wrap: (t) =>
        `Extract the key facts, names, dates and action items from the following text as a short list:\n\n${t}`,
    },
    reply: {
      label: "Reply",
      system: "You are a helpful, polite assistant.",
      wrap: (t) => `Draft a short, polite reply to the following message:\n\n${t}`,
    },
  };

  let status = null;
  let preset = "free";
  let running = null; // AbortController while a prompt streams
  let history = []; // in-memory only
  let viewing = null; // history id shown in the output card
  let notesList = [];

  function notesToken() {
    try {
      return sessionStorage.getItem("notes-token") || "";
    } catch {
      return "";
    }
  }

  function stripTokenFromUrl() {
    try {
      const url = new URL(window.location.href);
      if (!url.searchParams.has("token")) return;
      url.searchParams.delete("token");
      const next = url.pathname + url.search + url.hash;
      window.history.replaceState(null, "", next);
    } catch {
      /* ignore */
    }
  }

  function authHeaders(extra) {
    const headers = Object.assign({}, extra || {});
    const tok = notesToken();
    if (tok) {
      headers["X-Notes-Token"] = tok;
      headers.Authorization = "Bearer " + tok;
    }
    return headers;
  }

  // ------------------------------------------------------------ helpers

  function el(tag, props = {}, ...children) {
    const node = document.createElement(tag);
    for (const [k, v] of Object.entries(props)) {
      if (k === "class") node.className = v;
      else if (k === "style") node.setAttribute("style", v);
      else if (k.startsWith("data-") || k.startsWith("aria-")) node.setAttribute(k, v);
      else node[k] = v;
    }
    for (const c of children) {
      if (c == null || c === false) continue;
      node.append(c instanceof Node ? c : document.createTextNode(String(c)));
    }
    return node;
  }

  function fmtMiB(mib) {
    if (mib == null) return "";
    return mib >= 1024 ? `${(mib / 1024).toFixed(2)} GiB` : `${Math.round(mib)} MiB`;
  }

  function ago(secs) {
    if (secs == null) return "never";
    if (secs < 2) return "just now";
    if (secs < 60) return `${secs}s ago`;
    return `${Math.floor(secs / 60)}m ago`;
  }

  function plural(n, word) {
    return `${n} ${word}${n === 1 ? "" : "s"}`;
  }

  function devColor(i) {
    return `var(--dev-${i % 5})`;
  }

  // ------------------------------------------------------------ polling

  async function poll() {
    try {
      const res = await fetch("/api/inference/status", {
        cache: "no-store",
        headers: authHeaders(),
      });
      if (res.status === 401) {
        $("view-offline").hidden = true;
        $("view-main").hidden = false;
        $("view-helper").hidden = true;
        $("auth-card").hidden = false;
        $("role-badge").textContent = "Locked";
        return;
      }
      if (!res.ok) throw new Error(String(res.status));
      status = await res.json();
      $("view-offline").hidden = true;
      $("auth-card").hidden = true;
      if (status.role === "helper") renderHelper(status);
      else {
        renderMain(status);
        refreshNotes();
      }
    } catch {
      $("view-offline").hidden = false;
      $("view-main").hidden = true;
      $("view-helper").hidden = true;
      $("role-badge").textContent = "Offline";
    } finally {
      setTimeout(poll, POLL_MS);
    }
  }

  // ------------------------------------------------------------ main view

  function renderMain(s) {
    $("view-main").hidden = false;
    $("view-helper").hidden = true;
    $("role-badge").textContent = "Coordinator";
    $("title").textContent = s.notes_demo ? "Household notes pool" : "Local inference pool";
    $("lede").textContent = s.notes_extractive
      ? "No language model is loaded. Matching notes are quoted so you can test the pool."
      : s.notes_demo
        ? "Ask about facts scattered across computer A, laptop B, and a phone. Retrieved notes go to the loaded model."
        : "Type a prompt here. It runs on one model split across the machines below, all on your own network.";
    $("oneshot-note").hidden = s.interactive || s.notes_demo;
    const extractiveBanner = $("extractive-banner");
    if (extractiveBanner) extractiveBanner.hidden = !s.notes_extractive;

    renderStepper(s);
    renderEngineError(s);
    renderPoolWarnings(s);
    renderMachines(s);
    renderWorkspace(s);
    renderNotes(s);
  }

  function renderNotes(s) {
    const card = $("notes-card");
    const count = s.notes_count || 0;
    card.hidden = count === 0 && !s.notes_demo;
    $("notes-count").textContent = `${count} note${count === 1 ? "" : "s"}`;
    $("notes-hint").textContent = s.notes_extractive
      ? "No language model is loaded. Answers quote matching notes; they are not model generations."
      : s.notes_demo
        ? "Matching notes are retrieved into the prompt for the loaded model. Weights are not updated."
        : "Matching notes are retrieved into the prompt. Weights are not updated.";
    const list = $("notes-list");
    list.replaceChildren(
      ...notesList.map((n) =>
        el(
          "li",
          {},
          el("span", { class: "tag muted" }, n.device),
          el("strong", {}, n.title),
          el("span", { class: "meta" }, n.text)
        )
      )
    );
    const hits = s.notes_hits || [];
    $("notes-hits").hidden = hits.length === 0;
    $("notes-hits-list").replaceChildren(
      ...hits.map((h) => {
        const rec = h.record || h;
        return el(
          "li",
          {},
          el("span", { class: "tag" }, rec.device || ""),
          el("strong", {}, rec.title || ""),
          el("span", { class: "meta" }, rec.text || "")
        );
      })
    );
  }

  async function refreshNotes() {
    try {
      const res = await fetch("/api/notes", { cache: "no-store", headers: authHeaders() });
      if (!res.ok) return;
      const data = await res.json();
      notesList = data.notes || [];
      if (status) renderNotes(status);
    } catch {
      /* next poll */
    }
  }

  function renderPoolWarnings(s) {
    const localOnly = !!s.local_only && !s.notes_demo;
    $("local-only-banner").hidden = !localOnly;

    const missing = s.missing_endpoints || [];
    const lost = !localOnly && missing.length > 0;
    $("helper-lost-banner").hidden = !lost;
    if (lost) {
      $("helper-lost-msg").textContent =
        `The loaded model still expects ${missing.join(", ")}, but those helpers ` +
        "stopped announcing. The next prompt may fail. Reload once replacements " +
        "are live, or continue only if you know the RPC workers are still up.";
    }
  }

  function renderStepper(s) {
    const state = s.engine.state;
    const need = s.wait_for_helpers;
    const live = s.live_helpers;
    const machines = s.active_rpc.length + 1;
    const started = state === "loading" || state === "ready" || state === "error";
    const steps = { find: "", load: "", ready: "" };

    if (state === "one_shot") {
      steps.find = "done";
      $("why-find").textContent = `${plural(live, "helper")} found.`;
      $("why-load").textContent = "Handled by llama-cli on the command line.";
      $("why-ready").textContent = "Restart with --interactive to prompt from here.";
    } else {
      if (started || live >= need) {
        steps.find = "done";
        $("why-find").textContent =
          live === 0
            ? "No helpers: the model runs on this machine only."
            : `${plural(live, "helper")} announcing a llama.cpp RPC worker.`;
      } else {
        steps.find = "active";
        $("why-find").textContent =
          `Listening on the p2p-inference topic for helpers. Found ${live} of ${need}. ` +
          "If none appear, connect one from the Peers tab on the right.";
      }

      if (state === "idle") {
        $("why-load").textContent = "Starts by itself once enough machines are found.";
      } else if (state === "loading") {
        steps.load = "active";
        $("why-load").textContent =
          `Copying the model's layers to ${plural(machines, "machine")}. ` +
          "This happens once per session and can take a minute.";
      } else if (state === "ready") {
        steps.load = "done";
        $("why-load").textContent = `Layers are held by ${plural(machines, "machine")}.`;
      } else if (state === "error") {
        steps.load = "failed";
        $("why-load").textContent = "Something went wrong. See below.";
      }

      if (state === "ready") {
        steps.ready = "done";
        $("why-ready").textContent = `Prompts run across ${plural(machines, "machine")}, all on this network.`;
      } else {
        $("why-ready").textContent = "";
      }
    }

    for (const li of $("stepper").children) {
      li.className = steps[li.dataset.step] || "";
    }
  }

  function renderEngineError(s) {
    const isErr = s.engine.state === "error";
    $("engine-error").hidden = !isErr;
    if (!isErr) return;
    $("engine-error-msg").textContent = s.engine.message;
    $("engine-tail").textContent = (s.engine_tail || []).join("\n") || "(no output captured)";
    $("retry-btn").textContent =
      s.live_helpers > 0 ? `Try again with ${plural(s.live_helpers + 1, "machine")}` : "Try again";
  }

  function renderMachines(s) {
    const list = $("machines");
    list.replaceChildren();
    const state = s.engine.state;
    const started = state === "loading" || state === "ready" || state === "error";

    s.machines.forEach((m, i) => {
      const tags = [];
      if (m.kind === "local") {
        tags.push(el("span", { class: "tag muted" }, "you"));
      } else if (m.stale) {
        tags.push(el("span", { class: "tag bad" }, m.in_use ? "lost (in use)" : "not responding"));
      } else if (m.in_use) {
        tags.push(el("span", { class: "tag" }, "in pool"));
      } else if (started) {
        tags.push(el("span", { class: "tag warn" }, "new: reload to use"));
      } else {
        tags.push(el("span", { class: "tag muted" }, "found"));
      }

      const meta = [];
      if (m.kind === "local") {
        meta.push("coordinator · tokenises the prompt and assembles the answer");
      } else {
        meta.push(m.endpoint);
        if (m.free_ram_mb) meta.push(`${fmtMiB(m.free_ram_mb)} RAM free`);
        if (m.free_vram_mb) meta.push(`${fmtMiB(m.free_vram_mb)} VRAM free`);
        if (m.last_seen_secs != null) meta.push(`seen ${ago(m.last_seen_secs)}`);
      }

      list.append(
        el(
          "li",
          { class: "machine" },
          el("span", { class: "swatch", style: `background:${devColor(i)}` }),
          el(
            "div",
            {},
            el("span", { class: "name" }, m.label),
            ...tags,
            el("span", { class: "meta" }, meta.join(" · "))
          ),
          el("span", { class: "share" }, m.mib != null ? fmtMiB(m.mib) : started ? "—" : "")
        )
      );
    });

    // Split bar (M2): how the weights ended up across devices.
    const withShare = s.machines.map((m, i) => ({ m, i })).filter(({ m }) => m.mib > 0);
    const total = withShare.reduce((a, { m }) => a + m.mib, 0);
    $("split").hidden = total <= 0;
    if (total > 0) {
      const bar = $("split-bar");
      bar.replaceChildren(
        ...withShare.map(({ m, i }) =>
          el("span", {
            style: `width:${((m.mib / total) * 100).toFixed(2)}%;background:${devColor(i)}`,
            title: `${m.label}: ${fmtMiB(m.mib)}`,
          })
        )
      );
      const parts = withShare.map(
        ({ m }) => `${Math.round((m.mib / total) * 100)}% ${m.kind === "local" ? "here" : `on ${m.label}`}`
      );
      const caption = `Model weights (${fmtMiB(total)}): ${parts.join(", ")}.`;
      $("split-caption").textContent = caption;
      bar.setAttribute("aria-label", caption);
    }

    // Restart / start-now button.
    const btn = $("restart-btn");
    btn.classList.remove("attention");
    btn.hidden = true;
    if (s.interactive && state !== "loading" && state !== "error") {
      const n = s.live_helpers + 1;
      if (s.pool_changed) {
        btn.hidden = false;
        btn.classList.add("attention");
        btn.textContent = `Reload with ${plural(n, "machine")}`;
      } else if (state === "idle" && s.live_helpers > 0) {
        btn.hidden = false;
        btn.textContent = `Start now with ${plural(n, "machine")}`;
      }
    }

    let hint = "";
    if (s.notes_extractive) {
      hint = "No language model is loaded. This panel quotes retrieved notes. Helpers are optional.";
    } else if (s.notes_demo) {
      hint = "Notes are retrieved into the loaded model. Helpers are optional.";
    } else if (s.local_only) {
      hint =
        s.use_split === false
          ? "This run is local-only (" + (s.split_mode || "auto") + "). Helpers are not used."
          : "Model loaded without --rpc. This is local-only — not a pooled run. Find helpers, then reload.";
    } else if ((s.missing_endpoints || []).length > 0) {
      hint =
        "One or more helpers used at load time are no longer announcing. Reload when the pool is healthy again.";
    } else if (s.pool_changed) {
      hint =
        "The pool changed since the model was loaded. llama.cpp fixes its machines at load time, so reloading is needed to use the new set.";
    } else if (s.machines.length === 1) {
      hint = "Only this machine so far. Helpers appear here when their announce arrives over gossip.";
    }
    $("machines-hint").textContent = hint;
  }

  function renderWorkspace(s) {
    const model = $("model-name");
    model.hidden = !s.model;
    model.textContent = s.model || "";
    model.title = s.model || "";

    if (running) return; // run/stop buttons are owned by the active run

    let reason = "";
    if (!s.interactive && !s.notes_demo) reason = "One-shot mode";
    else if (s.notes_demo) reason = "";
    else if (s.engine.state === "idle") reason = "Waiting for machines…";
    else if (s.engine.state === "loading") reason = "Loading the model…";
    else if (s.engine.state === "error") reason = "Model not loaded";
    const empty = $("prompt").value.trim() === "";
    $("run-reason").textContent = reason;
    $("run-btn").disabled = !!reason || empty;
  }

  async function restartEngine() {
    if (status && status.live_helpers === 0) {
      const ok = window.confirm(
        "No helpers are announcing right now. Reloading will run the model on this machine only (not a pooled split). Continue?"
      );
      if (!ok) return;
    }
    try {
      const res = await fetch("/api/inference/restart", {
        method: "POST",
        headers: authHeaders(),
      });
      if (!res.ok) $("machines-hint").textContent = await res.text();
    } catch {
      /* next poll shows offline state */
    }
  }

  // ------------------------------------------------------------ running prompts

  function setPreset(name) {
    preset = name;
    for (const chip of document.querySelectorAll(".chip")) {
      chip.setAttribute("aria-checked", String(chip.dataset.preset === name));
    }
    $("prompt").placeholder =
      name === "free"
        ? "Ask a question, or paste text to work on. It is processed only by the machines listed above."
        : `Paste the text to ${PRESETS[name].label.toLowerCase()}. It is processed only by the machines listed above.`;
  }

  async function run() {
    const text = $("prompt").value.trim();
    if (!text || running || !status) return;
    if (!status.notes_demo && status.engine.state !== "ready") return;

    const p = PRESETS[preset];
    const entry = {
      id: Date.now(),
      task: p.label,
      input: text,
      output: "",
      receipt: null,
      error: null,
      at: new Date(),
    };
    history.unshift(entry);
    viewing = entry.id;

    const out = $("output");
    $("output-card").hidden = false;
    $("output-title").textContent = "Response";
    $("receipt").hidden = true;
    out.textContent = "";
    out.className = "output streaming";

    running = new AbortController();
    $("run-btn").disabled = true;
    $("stop-btn").hidden = false;
    $("run-reason").textContent = "Running on the pool…";

    try {
      const res = await fetch("/api/inference/generate", {
        method: "POST",
        headers: authHeaders({ "content-type": "application/json" }),
        body: JSON.stringify({
          prompt: p.wrap(text),
          system: p.system,
          max_tokens: Number($("max-tokens").value) || 256,
          temperature: Number($("temperature").value),
        }),
        signal: running.signal,
      });
      if (!res.ok) throw new Error((await res.text()) || `HTTP ${res.status}`);

      const reader = res.body.getReader();
      const decoder = new TextDecoder();
      let buf = "";
      for (;;) {
        const { value, done } = await reader.read();
        if (done) break;
        buf += decoder.decode(value, { stream: true });
        let cut;
        while ((cut = buf.indexOf("\n\n")) !== -1) {
          handleSse(buf.slice(0, cut), entry);
          buf = buf.slice(cut + 2);
        }
      }
    } catch (e) {
      if (e.name === "AbortError") {
        entry.error = entry.output ? null : "Stopped before any output.";
        entry.stopped = true;
      } else {
        entry.error = String(e.message || e);
      }
    } finally {
      running = null;
      $("stop-btn").hidden = true;
      $("run-reason").textContent = "";
      out.classList.remove("streaming");
      showEntry(entry);
      renderHistory();
      if (status) renderWorkspace(status);
    }
  }

  function handleSse(block, entry) {
    let event = "message";
    let data = "";
    for (const line of block.split("\n")) {
      if (line.startsWith("event:")) event = line.slice(6).trim();
      else if (line.startsWith("data:")) data += line.slice(5).trim();
    }
    if (!data) return;
    let payload;
    try {
      payload = JSON.parse(data);
    } catch {
      return;
    }
    if (event === "token") {
      entry.output += payload.t;
      if (viewing === entry.id) $("output").textContent = entry.output;
    } else if (event === "done") {
      entry.receipt = payload;
    } else if (event === "error") {
      entry.error = payload.message;
    }
  }

  function showEntry(entry) {
    viewing = entry.id;
    const out = $("output");
    $("output-card").hidden = false;
    $("output-title").textContent = `Response · ${entry.task}`;
    out.textContent = entry.output || entry.error || "";
    out.classList.toggle("failed", !entry.output && !!entry.error);

    const r = entry.receipt;
    const receipt = $("receipt");
    receipt.hidden = !r && !entry.stopped;
    receipt.replaceChildren();
    if (r) {
      const extractive = !!r.extractive;
      const localOnly = !extractive && (!r.rpc || r.rpc.length === 0);
      const helpers = extractive
        ? "none — notes demo"
        : localOnly
          ? "none — local only"
          : r.rpc.join(", ");
      const rows = [
        ["Model", r.model || "—"],
        [
          "Machines",
          extractive
            ? "1 (notes demo)"
            : localOnly
              ? "1 (this machine only)"
              : `${r.machines} (this + ${r.rpc.length})`,
        ],
        ["Tokens", r.prompt_tokens != null ? `${r.tokens} out · ${r.prompt_tokens} in` : `${r.tokens}`],
        ["Time", `${(r.elapsed_ms / 1000).toFixed(1)}s · ${r.tokens_per_sec.toFixed(1)} tok/s`],
        ["Helpers used", helpers],
      ];
      if (r.notes && r.notes.length) {
        rows.push([
          "Notes used",
          r.notes.map((n) => `${n.device} / ${n.title}`).join(", "),
        ]);
      }
      for (const [k, v] of rows) receipt.append(el("div", {}, el("dt", {}, k), el("dd", {}, v)));
      receipt.append(
        el(
          "div",
          { class: "wide" + (localOnly ? " warn" : "") },
          extractive
            ? "Quoted notes only. No language model was loaded, so this is not a model answer."
            : localOnly
              ? "Local-only run: no helper RPC endpoints were in the loaded model. Not a pooled split."
              : "No cloud API called. Computed only by the machines listed, over your local network."
        )
      );
    } else if (entry.stopped) {
      receipt.append(el("div", { class: "wide" }, "Stopped by you. Partial output shown."));
    }
    renderHistory();
  }

  function renderHistory() {
    $("history-card").hidden = history.length === 0;
    const list = $("history");
    list.replaceChildren(
      ...history.map((h) =>
        el(
          "li",
          {},
          el(
            "button",
            {
              type: "button",
              "aria-current": String(h.id === viewing),
              onclick: () => {
                if (!running) showEntry(h);
              },
            },
            el("span", { class: "task" }, h.task),
            el("span", { class: "snippet" }, h.input.replace(/\s+/g, " ")),
            el(
              "span",
              { class: "when" },
              h.at.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })
            )
          )
        )
      )
    );
  }

  async function copyOutput() {
    const text = $("output").textContent;
    const btn = $("copy-btn");
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      const range = document.createRange();
      range.selectNodeContents($("output"));
      const sel = getSelection();
      sel.removeAllRanges();
      sel.addRange(range);
      document.execCommand("copy");
      sel.removeAllRanges();
    }
    btn.textContent = "Copied";
    setTimeout(() => (btn.textContent = "Copy"), 1200);
  }

  // ------------------------------------------------------------ helper view

  function renderHelper(s) {
    $("view-helper").hidden = false;
    $("view-main").hidden = true;
    $("role-badge").textContent = "Helper";
    $("title").textContent = "Pool helper";
    $("lede").textContent =
      "This machine holds part of a model for a coordinator on your network.";

    const worker = s.rpc_worker_up;
    const announced = s.last_announce_secs != null;
    const peers = s.connected_peers;
    const pulse = $("helper-pulse");

    let headline;
    let sub;
    if (worker === false) {
      pulse.className = "pulse bad";
      headline = "RPC worker stopped";
      sub = "ggml-rpc-server exited. Restart this helper to rejoin the pool.";
    } else if (!announced) {
      pulse.className = "pulse warn";
      headline = "Joining the network…";
      sub = "Waiting for the gossip mesh to form before announcing. This usually takes a few seconds after a peer connects.";
    } else if (s.coordinator_offline) {
      pulse.className = "pulse bad";
      headline = "Coordinator offline";
      sub = "The main node stopped sending heartbeats. This helper does not run prompts. Restart the coordinator, then leave this helper running.";
    } else if (peers === 0 && !s.coordinator_peer_id) {
      pulse.className = "pulse warn";
      headline = "Ready, waiting for a coordinator";
      sub = "No coordinator heartbeat yet. A coordinator can find this machine from its Peers tab, or dial it directly.";
    } else {
      pulse.className = "pulse";
      headline = "Lending compute to the pool";
      sub = `Connected to ${plural(peers, "peer")}. Leave this running while others use the model.`;
    }
    $("helper-headline").textContent = headline;
    $("helper-sub").textContent = sub;

    $("helper-endpoint").textContent = s.rpc_endpoint || "—";
    const tag = $("helper-worker");
    if (worker === true) {
      tag.className = "tag";
      tag.textContent = "running";
    } else if (worker === false) {
      tag.className = "tag bad";
      tag.textContent = "exited";
    } else {
      tag.className = "tag muted";
      tag.textContent = "started separately";
    }
    $("helper-announce").textContent = announced
      ? `every ${s.announce_every_secs}s · last ${ago(s.last_announce_secs)}`
      : "not yet (mesh forming)";
    $("helper-peers").textContent = String(peers);
    const coord = $("helper-coord");
    if (coord) {
      if (s.coordinator_offline) coord.textContent = "offline";
      else if (s.coordinator_peer_id) coord.textContent = "heartbeat ok";
      else coord.textContent = "not seen yet";
    }
  }

  // ------------------------------------------------------------ wiring

  for (const chip of document.querySelectorAll(".chip")) {
    chip.addEventListener("click", () => setPreset(chip.dataset.preset));
  }
  $("prompt").addEventListener("input", () => status && renderWorkspace(status));
  $("prompt").addEventListener("keydown", (e) => {
    if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      run();
    }
  });
  $("run-btn").addEventListener("click", run);
  $("stop-btn").addEventListener("click", () => running && running.abort());
  $("copy-btn").addEventListener("click", copyOutput);
  $("restart-btn").addEventListener("click", restartEngine);
  $("retry-btn").addEventListener("click", restartEngine);
  $("auth-btn").addEventListener("click", () => {
    const value = $("ui-password").value.trim();
    try {
      sessionStorage.setItem("notes-token", value);
    } catch {
      /* ignore */
    }
    poll();
  });
  $("notes-ingest-btn").addEventListener("click", async () => {
    try {
      await fetch("/api/notes/ingest", { method: "POST", headers: authHeaders() });
      refreshNotes();
    } catch {
      /* next poll */
    }
  });

  stripTokenFromUrl();

  if (!/Mac|iPhone|iPad/.test(navigator.platform)) {
    const kbd = document.querySelector("#run-btn kbd");
    if (kbd) kbd.textContent = "Ctrl↵";
  }

  poll();
})();
