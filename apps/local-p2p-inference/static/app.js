(() => {
  const roleEl = document.getElementById("role");
  const logEl = document.getElementById("log");
  const titleEl = document.getElementById("title");

  const params = new URLSearchParams(location.search);
  const roleHint = params.get("role");
  if (roleHint) {
    roleEl.textContent = roleHint;
    titleEl.textContent = `local P2P inference · ${roleHint}`;
  } else {
    roleEl.textContent = document.title.includes("helper")
      ? "helper (rpc-server side)"
      : document.title.includes("main")
        ? "main (llama-cli side)"
        : "see process CLI role";
  }

  function add(line) {
    const li = document.createElement("li");
    li.textContent = line;
    logEl.prepend(li);
    while (logEl.children.length > 40) logEl.lastChild.remove();
  }

  // Parent forge-ui chrome owns the mesh WS; this panel just shows a short
  // local note so the left pane is not empty.
  add("Open the mesh panel on the right to watch peers connect.");
  add("Helper announces rpc host:port over gossip; main fills --rpc.");
})();
