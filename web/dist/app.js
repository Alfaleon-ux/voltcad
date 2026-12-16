const BUILD_ID = "20261216130514-bbb6cf3";
const OFFICIAL_URL = "https://voltcad.airaalfariors.workers.dev";
const ALLOWED_HOSTS = new Set(["voltcad.airaalfariors.workers.dev", "localhost", "127.0.0.1"]);

const $ = (id) => document.getElementById(id);

let currentScope = "";
let currentMe = null;

async function api(method, path, body) {
  const headers = {};
  if (currentScope) headers["x-voltcad-scope"] = currentScope;
  if (body !== undefined) headers["content-type"] = "application/json";
  const res = await fetch(`/api${path}`, {
    method,
    credentials: "same-origin",
    headers,
    body: body !== undefined ? JSON.stringify(body) : undefined,
  });
  const text = await res.text();
  let data = {};
  try {
    data = text ? JSON.parse(text) : {};
  } catch {
    data = {};
  }
  if (!res.ok) {
    const err = new Error(data.error || `Server returned ${res.status}`);
    err.status = res.status;
    throw err;
  }
  return data;
}

function showAuthError(msg) {
  const box = $("auth-error");
  box.textContent = msg;
  box.hidden = false;
}

function openModal(title, render) {
  $("modal-title").textContent = title;
  const body = $("modal-body");
  body.replaceChildren();
  render(body);
  const dlg = $("ws-modal");
  if (!dlg.open) dlg.showModal();
}

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function openNewWorkspaceModal() {
  openModal("Create workspace", (body) => {
    const form = el("form", "modal-form");
    const input = el("input", "modal-input");
    input.type = "text";
    input.required = true;
    input.maxLength = 100;
    input.placeholder = "Workspace name (e.g. Plant A)";
    const submit = el("button", "bar-btn bar-btn-accent", "Create");
    submit.type = "submit";
    form.append(input, submit);

    const errBox = el("p", "modal-msg");
    errBox.hidden = true;

    form.addEventListener("submit", async (e) => {
      e.preventDefault();
      errBox.hidden = true;
      submit.disabled = true;
      try {
        await api("POST", "/workspaces", { name: input.value.trim() });
        location.reload();
      } catch (err) {
        errBox.textContent = err.message;
        errBox.hidden = false;
        submit.disabled = false;
      }
    });

    body.append(form, errBox);
    queueMicrotask(() => input.focus());
  });
}

async function openMembersModal() {
  openModal(`Members · ${currentMe.workspace.name}`, async (body) => {
    const loading = el("p", "modal-row-sub", "Loading members…");
    body.append(loading);
    let data;
    try {
      data = await api("GET", "/members");
    } catch (err) {
      loading.textContent = err.message;
      loading.className = "modal-msg";
      return;
    }
    body.replaceChildren();
    const isOwner = currentMe.workspace.role === "owner";
    const errBox = el("p", "modal-msg");
    errBox.hidden = true;

    if (isOwner) {
      const form = el("form", "modal-form");
      const input = el("input", "modal-input");
      input.type = "email";
      input.required = true;
      input.placeholder = "Invite teammate by Google email…";
      const submit = el("button", "bar-btn bar-btn-accent", "Invite");
      submit.type = "submit";
      form.append(input, submit);
      form.addEventListener("submit", async (e) => {
        e.preventDefault();
        errBox.hidden = true;
        submit.disabled = true;
        try {
          await api("POST", "/invites", { email: input.value.trim() });
          openMembersModal();
        } catch (err) {
          errBox.textContent = err.message;
          errBox.hidden = false;
          submit.disabled = false;
        }
      });
      body.append(form);
    }

    body.append(errBox);
    body.append(el("p", "modal-section-label", "Active members"));
    const memberList = el("div", "modal-list");
    for (const m of data.members) {
      const row = el("div", "modal-row");
      const meta = el("div", "modal-row-meta");
      meta.append(
        el("span", "modal-row-title", `${m.name} (${m.role})`),
        el("span", "modal-row-sub", m.email),
      );
      row.append(meta);
      const isSelf = m.id === currentMe.user.id;
      if (isSelf || isOwner) {
        const btn = el("button", "bar-btn bar-btn-danger", isSelf ? "Leave" : "Remove");
        btn.type = "button";
        btn.addEventListener("click", async () => {
          errBox.hidden = true;
          btn.disabled = true;
          try {
            await api("DELETE", `/members/${encodeURIComponent(m.id)}`);
            if (isSelf) location.reload();
            else openMembersModal();
          } catch (err) {
            errBox.textContent = err.message;
            errBox.hidden = false;
            btn.disabled = false;
          }
        });
        row.append(btn);
      }
      memberList.append(row);
    }
    body.append(memberList);

    if (data.invites.length > 0) {
      body.append(el("p", "modal-section-label", "Pending invitations"));
      const invList = el("div", "modal-list");
      for (const email of data.invites) {
        const row = el("div", "modal-row");
        const meta = el("div", "modal-row-meta");
        meta.append(el("span", "modal-row-title", email));
        row.append(meta);
        if (isOwner) {
          const btn = el("button", "bar-btn", "Revoke");
          btn.type = "button";
          btn.addEventListener("click", async () => {
            errBox.hidden = true;
            btn.disabled = true;
            try {
              await api("DELETE", `/invites/${encodeURIComponent(email)}`);
              openMembersModal();
            } catch (err) {
              errBox.textContent = err.message;
              errBox.hidden = false;
              btn.disabled = false;
            }
          });
          row.append(btn);
        }
        invList.append(row);
      }
      body.append(invList);
    }
  });
}

function openInvitesModal() {
  openModal("Pending invitations", (body) => {
    const errBox = el("p", "modal-msg");
    errBox.hidden = true;
    const list = el("div", "modal-list");
    for (const inv of currentMe.invites) {
      const row = el("div", "modal-row");
      const meta = el("div", "modal-row-meta");
      meta.append(el("span", "modal-row-title", inv.name));
      const join = el("button", "bar-btn bar-btn-accent", "Join");
      join.type = "button";
      join.addEventListener("click", async () => {
        errBox.hidden = true;
        join.disabled = true;
        try {
          await api("POST", `/join/${encodeURIComponent(inv.id)}`);
          location.reload();
        } catch (err) {
          errBox.textContent = err.message;
          errBox.hidden = false;
          join.disabled = false;
        }
      });
      row.append(meta, join);
      list.append(row);
    }
    body.append(errBox, list);
  });
}

function setupBar(me) {
  currentMe = me;
  const select = $("ws-select");
  select.replaceChildren();
  for (const ws of me.workspaces) {
    const opt = document.createElement("option");
    opt.value = ws.id;
    opt.textContent = ws.name;
    opt.selected = ws.id === me.workspace.id;
    select.append(opt);
  }
  select.addEventListener("change", async () => {
    select.disabled = true;
    try {
      await api("POST", `/switch/${encodeURIComponent(select.value)}`);
      location.reload();
    } catch (err) {
      select.value = me.workspace.id;
      select.disabled = false;
      openModal("Could not switch workspace", (body) => {
        body.append(el("p", "modal-msg", err.message));
      });
    }
  });

  $("user-label").textContent = me.user.name || me.user.email;
  $("ws-new-btn").addEventListener("click", openNewWorkspaceModal);
  $("ws-members-btn").addEventListener("click", openMembersModal);

  const invBtn = $("ws-invites-btn");
  if (me.invites.length > 0) {
    invBtn.textContent = `Invites (${me.invites.length})`;
    invBtn.hidden = false;
    invBtn.addEventListener("click", openInvitesModal);
  }

  $("logout-btn").addEventListener("click", async () => {
    $("logout-btn").disabled = true;
    try {
      await api("POST", "/logout");
    } finally {
      location.reload();
    }
  });

  $("modal-close").addEventListener("click", () => $("ws-modal").close());
  $("ws-modal").addEventListener("click", (e) => {
    if (e.target === $("ws-modal")) $("ws-modal").close();
  });
}

async function bootWasm() {
  const status = $("wasm-status");
  const probe = document.createElement("canvas");
  if (!probe.getContext("webgl2")) {
    status.textContent = "WebGL2 is required to run VoltCAD in this browser. Please enable hardware acceleration or use a modern browser.";
    const spin = $("wasm-loading").querySelector(".spinner");
    if (spin) spin.hidden = true;
    return;
  }
  try {
    const { default: init } = await import(`./pkg/voltcad.js?v=${encodeURIComponent(BUILD_ID)}`);
    await init();
    $("wasm-loading").hidden = true;
  } catch (err) {
    console.error("VoltCAD WASM failed to start:", err);
    status.textContent = `Failed to load VoltCAD engine: ${err?.message || err}`;
    const spin = $("wasm-loading").querySelector(".spinner");
    if (spin) spin.hidden = true;
  }
}

async function main() {
  const host = window.location.hostname.toLowerCase();
  if (window.top !== window.self || !ALLOWED_HOSTS.has(host)) {
    $("auth-checking").hidden = true;
    showAuthError(`This page can only run directly on the official VoltCAD host (${OFFICIAL_URL}).`);
    return;
  }

  const params = new URLSearchParams(window.location.search);
  const authError = params.get("auth_error");
  if (authError) {
    if (authError === "cancelled") {
      showAuthError("Google sign-in was cancelled. Please try again.");
    }
    history.replaceState(null, "", "/");
  }

  try {
    const me = await api("GET", "/me");
    currentScope = `${me.user.id}:${me.workspace.id}`;
    document.documentElement.setAttribute("data-scope", currentScope);
    setupBar(me);
    $("auth-gate").hidden = true;
    $("app-shell").hidden = false;
    await bootWasm();
  } catch (err) {
    $("auth-checking").hidden = true;
    $("auth-login").hidden = false;
    if (err.status && err.status !== 401) {
      showAuthError(err.message);
    } else if (!err.status) {
      showAuthError("Could not reach the VoltCAD server. Please reload the page.");
    }
  }
}

main();
