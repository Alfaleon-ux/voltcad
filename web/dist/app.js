const BUILD_ID = "20261217145325-4842603";
const OFFICIAL_URL = "https://voltcad.airaalfariors.workers.dev";
const ALLOWED_HOSTS = new Set(["voltcad.airaalfariors.workers.dev", "localhost", "127.0.0.1"]);

const $ = (id) => document.getElementById(id);

let currentScope = "";
let currentMe = null;
let wasmBooted = false;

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

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function initials(name) {
  const parts = String(name || "VC").trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return "VC";
  if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
  return (parts[0][0] + parts[1][0]).toUpperCase();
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

function applyScopeAttributes(me) {
  currentMe = me;
  currentScope = `${me.user.id}:${me.workspace.id}`;
  const root = document.documentElement;
  root.setAttribute("data-scope", currentScope);
  root.setAttribute("data-display-name", me.user.displayName || "VoltCAD User");
  root.setAttribute("data-workspace-name", me.workspace.name || "Personal Workspace");
  root.setAttribute("data-workspace-role", me.workspace.role || "owner");
  root.setAttribute("data-workspace-visibility", me.workspace.visibility || "private");
  root.setAttribute("data-user-prefs", JSON.stringify(me.workspace.userPrefs || {}));
}

function refreshHeaderFromMe(me) {
  const displayName = me.user.displayName || "VoltCAD User";
  $("user-label").textContent = displayName;
  $("user-avatar").textContent = initials(displayName);
  $("ws-name-label").textContent = me.workspace.name;
  const visDot = $("ws-vis-dot");
  visDot.classList.toggle("is-public", me.workspace.visibility !== "private");
  visDot.title =
    me.workspace.visibility === "private"
      ? "Private workspace"
      : `Public (${me.workspace.visibility})`;

  const invBtn = $("ws-invites-btn");
  if (me.invites && me.invites.length > 0) {
    invBtn.textContent = `Invites (${me.invites.length})`;
    invBtn.hidden = false;
  } else {
    invBtn.hidden = true;
  }
}

// ---------------------------------------------------------------- Profile Onboarding (Re-Registration)

async function showOnboarding(me) {
  $("auth-gate").hidden = true;
  $("profile-gate").hidden = false;

  try {
    const prof = await api("GET", "/profile");
    if (prof.displayName) $("ob-display-name").value = prof.displayName;
    if (prof.fullName) $("ob-full-name").value = prof.fullName;
    if (prof.role) $("ob-role").value = prof.role;
    if (prof.organization) $("ob-org").value = prof.organization;
    if (prof.locale) $("ob-locale").value = prof.locale;
    $("ob-public-profile").checked = Boolean(prof.showPublicProfile);
  } catch {
    // keep defaults
  }

  $("ob-logout").onclick = async () => {
    await api("POST", "/logout").catch(() => {});
    location.reload();
  };

  $("onboarding-form").onsubmit = async (e) => {
    e.preventDefault();
    const errBox = $("ob-error");
    const submit = $("ob-submit");
    errBox.hidden = true;
    submit.disabled = true;
    try {
      await api("PUT", "/profile", {
        displayName: $("ob-display-name").value.trim(),
        fullName: $("ob-full-name").value.trim(),
        role: $("ob-role").value,
        organization: $("ob-org").value.trim(),
        locale: $("ob-locale").value,
        showPublicProfile: $("ob-public-profile").checked,
      });
      const updatedMe = await api("GET", "/me");
      applyScopeAttributes(updatedMe);
      $("profile-gate").hidden = true;
      await enterAuthenticatedApp(updatedMe);
    } catch (err) {
      errBox.textContent = err.message;
      errBox.hidden = false;
      submit.disabled = false;
    }
  };
}

// ---------------------------------------------------------------- User Settings Modal

async function openUserSettingsModal() {
  openModal("User Profile & Security", async (body) => {
    const loading = el("p", "modal-row-sub", "Decrypting profile…");
    body.append(loading);
    let prof;
    try {
      prof = await api("GET", "/profile");
    } catch (err) {
      loading.textContent = err.message;
      loading.className = "modal-msg";
      return;
    }
    body.replaceChildren();

    const badge = el("div", "enc-badge");
    badge.append(
      el("span", "enc-dot"),
      el("span", "", `${prof.encryption || "AES-256-GCM"} ENCRYPTED · EMAIL TERSEMBUNYI`),
    );

    const form = el("form", "form-stack");
    const mkField = (labelText, inputEl) => {
      const wrap = el("label", "field-label");
      wrap.append(el("span", "", labelText), inputEl);
      return wrap;
    };

    const inDisplay = el("input", "modal-input");
    inDisplay.type = "text";
    inDisplay.required = true;
    inDisplay.minLength = 2;
    inDisplay.maxLength = 50;
    inDisplay.value = prof.displayName || "";

    const inFull = el("input", "modal-input");
    inFull.type = "text";
    inFull.required = true;
    inFull.maxLength = 100;
    inFull.value = prof.fullName || "";

    const inRole = el("select", "modal-input");
    for (const optVal of [
      "Electrical Engineer",
      "Technician",
      "Student",
      "Educator",
      "Industrial Designer",
      "Hobbyist",
    ]) {
      const o = document.createElement("option");
      o.value = optVal;
      o.textContent = optVal;
      o.selected = prof.role === optVal;
      inRole.append(o);
    }

    const inOrg = el("input", "modal-input");
    inOrg.type = "text";
    inOrg.maxLength = 100;
    inOrg.value = prof.organization || "";

    const inLocale = el("select", "modal-input");
    for (const [val, txt] of [
      ["id", "Indonesia"],
      ["en", "English"],
    ]) {
      const o = document.createElement("option");
      o.value = val;
      o.textContent = txt;
      o.selected = (prof.locale || "id") === val;
      inLocale.append(o);
    }

    const inEmailReadonly = el("input", "modal-input");
    inEmailReadonly.type = "text";
    inEmailReadonly.readOnly = true;
    inEmailReadonly.disabled = true;
    inEmailReadonly.value = prof.email || "(tersimpan terenkripsi)";

    const checkRow = el("label", "check-line");
    const inPub = document.createElement("input");
    inPub.type = "checkbox";
    inPub.checked = Boolean(prof.showPublicProfile);
    checkRow.append(inPub, el("span", "", "Tampilkan Display Name pada workspace publik"));

    const msgBox = el("p", "modal-msg");
    msgBox.hidden = true;

    const actions = el("div", "form-actions");
    const saveBtn = el("button", "bar-btn bar-btn-accent", "Save Profile");
    saveBtn.type = "submit";
    const logoutAllBtn = el("button", "bar-btn bar-btn-danger", "Sign out all devices");
    logoutAllBtn.type = "button";
    actions.append(saveBtn, logoutAllBtn);

    form.append(
      mkField("Display Name (muncul di workspace & proyek)", inDisplay),
      mkField("Nama Lengkap (terenkripsi AES-256-GCM)", inFull),
      mkField("Profesi / Peran", inRole),
      mkField("Institusi / Perusahaan", inOrg),
      mkField("Bahasa", inLocale),
      mkField("Akun Google terverifikasi (tidak ditampilkan ke publik)", inEmailReadonly),
      checkRow,
      msgBox,
      actions,
    );

    form.addEventListener("submit", async (e) => {
      e.preventDefault();
      msgBox.hidden = true;
      saveBtn.disabled = true;
      try {
        await api("PUT", "/profile", {
          displayName: inDisplay.value.trim(),
          fullName: inFull.value.trim(),
          role: inRole.value,
          organization: inOrg.value.trim(),
          locale: inLocale.value,
          showPublicProfile: inPub.checked,
        });
        const updatedMe = await api("GET", "/me");
        applyScopeAttributes(updatedMe);
        refreshHeaderFromMe(updatedMe);
        msgBox.className = "modal-ok";
        msgBox.textContent = "Profil tersimpan dan terenkripsi.";
        msgBox.hidden = false;
      } catch (err) {
        msgBox.className = "modal-msg";
        msgBox.textContent = err.message;
        msgBox.hidden = false;
      } finally {
        saveBtn.disabled = false;
      }
    });

    logoutAllBtn.addEventListener("click", async () => {
      logoutAllBtn.disabled = true;
      await api("POST", "/logout-all").catch(() => {});
      location.reload();
    });

    body.append(badge, form);
  });
}

// ---------------------------------------------------------------- Workspace Settings Modal (Per-User + Owner)

async function openWorkspaceSettingsModal() {
  openModal(`Workspace Settings · ${currentMe.workspace.name}`, async (body) => {
    const loading = el("p", "modal-row-sub", "Loading workspace settings…");
    body.append(loading);
    let data;
    try {
      data = await api("GET", "/workspace/settings");
    } catch (err) {
      loading.textContent = err.message;
      loading.className = "modal-msg";
      return;
    }
    body.replaceChildren();
    const ws = data.workspace;
    const prefs = data.userPrefs || {};
    const isOwner = ws.role === "owner";

    const msgBox = el("p", "modal-msg");
    msgBox.hidden = true;

    // 1. Per-User Workspace Settings (available to owner, editor, and viewer)
    const userCard = el("div", "modal-card");
    userCard.append(el("p", "modal-section-label", "Preferensi Workspace Anda (Per User)"));
    const userForm = el("form", "form-stack");

    const gridSel = el("select", "modal-input");
    for (const g of [1.25, 2.5, 5, 10]) {
      const o = document.createElement("option");
      o.value = String(g);
      o.textContent = `${g} mm`;
      o.selected = Number(prefs.gridMm ?? 5) === g;
      gridSel.append(o);
    }

    const unitsSel = el("select", "modal-input");
    for (const [val, txt] of [
      ["true", "Metric (mm)"],
      ["false", "Imperial (inch)"],
    ]) {
      const o = document.createElement("option");
      o.value = val;
      o.textContent = txt;
      o.selected = String(prefs.unitsMm ?? true) === val;
      unitsSel.append(o);
    }

    const schemeSel = el("select", "modal-input");
    for (const [val, txt] of [
      ["0", "IEC 60446"],
      ["1", "US / Indonesia"],
      ["2", "Colour-blind safe"],
    ]) {
      const o = document.createElement("option");
      o.value = val;
      o.textContent = txt;
      o.selected = String(prefs.phaseScheme ?? 0) === val;
      schemeSel.append(o);
    }

    const autoSyncCheck = document.createElement("input");
    autoSyncCheck.type = "checkbox";
    autoSyncCheck.checked = prefs.autoSync !== false;
    const autoSyncLbl = el("label", "check-line");
    autoSyncLbl.append(autoSyncCheck, el("span", "", "Auto-sync perubahan proyek di workspace ini"));

    const compactCheck = document.createElement("input");
    compactCheck.type = "checkbox";
    compactCheck.checked = Boolean(prefs.compactToolbar);
    const compactLbl = el("label", "check-line");
    compactLbl.append(compactCheck, el("span", "", "Utamakan toolbar ringkas pada workspace ini"));

    const gridWrap = el("div", "field-grid");
    const mk = (lbl, node) => {
      const w = el("label", "field-label");
      w.append(el("span", "", lbl), node);
      return w;
    };
    gridWrap.append(
      mk("Default Grid", gridSel),
      mk("Unit Dimensi", unitsSel),
      mk("Skema Warna Fasa", schemeSel),
    );
    const savePrefsBtn = el("button", "bar-btn bar-btn-accent", "Save My Workspace Preferences");
    savePrefsBtn.type = "submit";
    userForm.append(gridWrap, autoSyncLbl, compactLbl, savePrefsBtn);

    userForm.addEventListener("submit", async (e) => {
      e.preventDefault();
      msgBox.hidden = true;
      savePrefsBtn.disabled = true;
      try {
        const res = await api("PUT", "/workspace/settings", {
          userPrefs: {
            gridMm: Number(gridSel.value),
            unitsMm: unitsSel.value === "true",
            phaseScheme: Number(schemeSel.value),
            autoSync: autoSyncCheck.checked,
            compactToolbar: compactCheck.checked,
          },
        });
        currentMe.workspace.userPrefs = res.userPrefs;
        applyScopeAttributes(currentMe);
        msgBox.className = "modal-ok";
        msgBox.textContent = "Preferensi workspace Anda tersimpan.";
        msgBox.hidden = false;
      } catch (err) {
        msgBox.className = "modal-msg";
        msgBox.textContent = err.message;
        msgBox.hidden = false;
      } finally {
        savePrefsBtn.disabled = false;
      }
    });
    userCard.append(userForm);
    body.append(userCard);

    // 2. Owner Workspace Sharing & Identity Settings
    if (isOwner) {
      const ownerCard = el("div", "modal-card");
      ownerCard.append(el("p", "modal-section-label", "Pengaturan Workspace & Publikasi (Owner)"));
      const ownerForm = el("form", "form-stack");

      const inName = el("input", "modal-input");
      inName.type = "text";
      inName.required = true;
      inName.maxLength = 100;
      inName.value = ws.name || "";

      const inDesc = el("input", "modal-input");
      inDesc.type = "text";
      inDesc.maxLength = 240;
      inDesc.placeholder = "Deskripsi singkat workspace kolaborasi";
      inDesc.value = ws.description || "";

      const visSel = el("select", "modal-input");
      for (const [val, txt] of [
        ["private", "Private (hanya kolaborator yang diundang)"],
        ["public_view", "Public View (siapa saja dengan tautan bisa lihat & fork)"],
        ["public_edit", "Public Edit (pengguna login dengan tautan bisa edit)"],
      ]) {
        const o = document.createElement("option");
        o.value = val;
        o.textContent = txt;
        o.selected = ws.visibility === val;
        visSel.append(o);
      }

      const roleSel = el("select", "modal-input");
      for (const [val, txt] of [
        ["editor", "Editor (bisa ubah & simpan)"],
        ["viewer", "Viewer (hanya lihat)"],
      ]) {
        const o = document.createElement("option");
        o.value = val;
        o.textContent = txt;
        o.selected = (ws.settings?.defaultInviteRole || "editor") === val;
        roleSel.append(o);
      }

      const forkCheck = document.createElement("input");
      forkCheck.type = "checkbox";
      forkCheck.checked = Boolean(ws.allowPublicFork);
      const forkLbl = el("label", "check-line");
      forkLbl.append(forkCheck, el("span", "", "Izinkan pengunjung menyalin (fork) proyek ke workspace mereka"));

      const saveOwnerBtn = el("button", "bar-btn bar-btn-accent", "Save Workspace Settings");
      saveOwnerBtn.type = "submit";

      ownerForm.append(
        mk("Nama Workspace", inName),
        mk("Deskripsi", inDesc),
        mk("Visibilitas", visSel),
        mk("Role Default Undangan", roleSel),
        forkLbl,
        saveOwnerBtn,
      );

      // Public share link box
      const shareSection = el("div", "form-stack");
      shareSection.append(el("p", "modal-section-label", "Public Share Link"));
      const shareBox = el("div", "share-box");
      const shareInput = el("input", "modal-input");
      shareInput.type = "text";
      shareInput.readOnly = true;
      shareInput.value = ws.shareSlug ? `${window.location.origin}/s/${ws.shareSlug}` : "Belum ada tautan publik";
      const copyBtn = el("button", "bar-btn", "Copy");
      copyBtn.type = "button";
      copyBtn.disabled = !ws.shareSlug;
      const genBtn = el("button", "bar-btn bar-btn-accent", ws.shareSlug ? "Reset Link" : "Create Link");
      genBtn.type = "button";
      const revokeBtn = el("button", "bar-btn bar-btn-danger", "Disable");
      revokeBtn.type = "button";
      revokeBtn.hidden = !ws.shareSlug;
      shareBox.append(shareInput);

      const shareBtns = el("div", "form-actions");
      shareBtns.append(copyBtn, genBtn, revokeBtn);
      shareSection.append(shareBox, shareBtns);

      copyBtn.addEventListener("click", async () => {
        if (!shareInput.value.startsWith("http")) return;
        await navigator.clipboard?.writeText(shareInput.value).catch(() => {});
        msgBox.className = "modal-ok";
        msgBox.textContent = "Link publik disalin ke clipboard.";
        msgBox.hidden = false;
      });

      genBtn.addEventListener("click", async () => {
        msgBox.hidden = true;
        genBtn.disabled = true;
        try {
          const r = await api("POST", "/workspace/share-link");
          openWorkspaceSettingsModal();
          await navigator.clipboard?.writeText(`${window.location.origin}${r.shareUrl}`).catch(() => {});
        } catch (err) {
          msgBox.className = "modal-msg";
          msgBox.textContent = err.message;
          msgBox.hidden = false;
          genBtn.disabled = false;
        }
      });

      revokeBtn.addEventListener("click", async () => {
        msgBox.hidden = true;
        revokeBtn.disabled = true;
        try {
          await api("DELETE", "/workspace/share-link");
          const updatedMe = await api("GET", "/me");
          applyScopeAttributes(updatedMe);
          refreshHeaderFromMe(updatedMe);
          openWorkspaceSettingsModal();
        } catch (err) {
          msgBox.className = "modal-msg";
          msgBox.textContent = err.message;
          msgBox.hidden = false;
          revokeBtn.disabled = false;
        }
      });

      ownerForm.addEventListener("submit", async (e) => {
        e.preventDefault();
        msgBox.hidden = true;
        saveOwnerBtn.disabled = true;
        try {
          await api("PUT", "/workspace/settings", {
            name: inName.value.trim(),
            description: inDesc.value.trim(),
            visibility: visSel.value,
            allowPublicFork: forkCheck.checked,
            settings: { defaultInviteRole: roleSel.value },
          });
          const updatedMe = await api("GET", "/me");
          applyScopeAttributes(updatedMe);
          refreshHeaderFromMe(updatedMe);
          openWorkspaceSettingsModal();
        } catch (err) {
          msgBox.className = "modal-msg";
          msgBox.textContent = err.message;
          msgBox.hidden = false;
          saveOwnerBtn.disabled = false;
        }
      });

      ownerCard.append(ownerForm, shareSection);
      body.append(ownerCard);
    }

    body.append(msgBox);
  });
}

// ---------------------------------------------------------------- Collaboration & Shared Workspaces Modal

async function openCollaborationModal() {
  openModal(`Collaboration · ${currentMe.workspace.name}`, async (body) => {
    const loading = el("p", "modal-row-sub", "Loading collaboration workspace…");
    body.append(loading);
    let data;
    try {
      data = await api("GET", "/collaborators");
    } catch (err) {
      loading.textContent = err.message;
      loading.className = "modal-msg";
      return;
    }
    body.replaceChildren();
    const isOwner = currentMe.workspace.role === "owner";
    const errBox = el("p", "modal-msg");
    errBox.hidden = true;

    // 1. Switch between Personal Workspace & Shared Workspaces
    if (currentMe.workspaces && currentMe.workspaces.length > 0) {
      body.append(el("p", "modal-section-label", "Your Workspaces (Personal & Shared With You)"));
      const wsList = el("div", "modal-list");
      for (const ws of currentMe.workspaces) {
        const active = ws.id === currentMe.workspace.id;
        const row = el("div", "modal-row");
        const meta = el("div", "modal-row-meta");
        const kind = ws.isPersonal ? "Personal" : `Shared (${ws.role})`;
        meta.append(
          el("span", "modal-row-title", ws.name),
          el("span", "modal-row-sub", `${kind} · ${ws.visibility}`),
        );
        row.append(meta);
        if (active) {
          row.append(el("span", "vis-badge", "ACTIVE"));
        } else {
          const btn = el("button", "bar-btn bar-btn-accent", "Open");
          btn.type = "button";
          btn.addEventListener("click", async () => {
            btn.disabled = true;
            try {
              await api("POST", `/switch/${encodeURIComponent(ws.id)}`);
              location.reload();
            } catch (err) {
              errBox.textContent = err.message;
              errBox.hidden = false;
              btn.disabled = false;
            }
          });
          row.append(btn);
        }
        wsList.append(row);
      }
      body.append(wsList);
    }

    // 2. Invite collaborator (owner only)
    if (isOwner) {
      body.append(el("p", "modal-section-label", "Invite Collaborator"));
      const form = el("form", "modal-form");
      const input = el("input", "modal-input");
      input.type = "email";
      input.required = true;
      input.placeholder = "Invite by Google email…";

      const roleSel = el("select", "modal-input modal-select-sm");
      for (const [val, txt] of [
        ["editor", "Editor"],
        ["viewer", "Viewer"],
      ]) {
        const o = document.createElement("option");
        o.value = val;
        o.textContent = txt;
        o.selected = (currentMe.workspace.settings?.defaultInviteRole || "editor") === val;
        roleSel.append(o);
      }

      const submit = el("button", "bar-btn bar-btn-accent", "Invite");
      submit.type = "submit";
      form.append(input, roleSel, submit);
      form.addEventListener("submit", async (e) => {
        e.preventDefault();
        errBox.hidden = true;
        submit.disabled = true;
        try {
          await api("POST", "/collaborators/invite", {
            email: input.value.trim(),
            role: roleSel.value,
          });
          openCollaborationModal();
        } catch (err) {
          errBox.textContent = err.message;
          errBox.hidden = false;
          submit.disabled = false;
        }
      });
      body.append(form);
    }

    body.append(errBox);
    body.append(el("p", "modal-section-label", "Collaborators"));
    const memberList = el("div", "modal-list");
    for (const m of data.members) {
      const row = el("div", "modal-row");
      const meta = el("div", "modal-row-meta");
      const isSelf = m.id === currentMe.user.id;
      meta.append(
        el("span", "modal-row-title", `${m.displayName}${isSelf ? " (Anda)" : ""}`),
        el("span", "modal-row-sub", `Role: ${m.role}`),
      );
      row.append(meta);
      const actions = el("div", "modal-row-actions");
      if (isOwner && !isSelf && m.role !== "owner") {
        const roleSel = el("select", "modal-input modal-select-sm");
        for (const r of ["editor", "viewer"]) {
          const o = document.createElement("option");
          o.value = r;
          o.textContent = r;
          o.selected = m.role === r;
          roleSel.append(o);
        }
        roleSel.addEventListener("change", async () => {
          errBox.hidden = true;
          roleSel.disabled = true;
          try {
            await api("PATCH", `/collaborators/${encodeURIComponent(m.id)}`, { role: roleSel.value });
            openCollaborationModal();
          } catch (err) {
            errBox.textContent = err.message;
            errBox.hidden = false;
            roleSel.disabled = false;
          }
        });
        actions.append(roleSel);
      }
      if ((isSelf && m.role !== "owner") || (isOwner && !isSelf)) {
        const btn = el("button", "bar-btn bar-btn-danger", isSelf ? "Leave" : "Remove");
        btn.type = "button";
        btn.addEventListener("click", async () => {
          errBox.hidden = true;
          btn.disabled = true;
          try {
            await api("DELETE", `/collaborators/${encodeURIComponent(m.id)}`);
            if (isSelf) location.reload();
            else openCollaborationModal();
          } catch (err) {
            errBox.textContent = err.message;
            errBox.hidden = false;
            btn.disabled = false;
          }
        });
        actions.append(btn);
      }
      row.append(actions);
      memberList.append(row);
    }
    body.append(memberList);

    if (data.invites && data.invites.length > 0) {
      body.append(el("p", "modal-section-label", "Pending Invitations"));
      const invList = el("div", "modal-list");
      for (const inv of data.invites) {
        const row = el("div", "modal-row");
        const meta = el("div", "modal-row-meta");
        meta.append(
          el("span", "modal-row-title", inv.label),
          el("span", "modal-row-sub", `Role: ${inv.role}`),
        );
        row.append(meta);
        if (isOwner) {
          const btn = el("button", "bar-btn", "Revoke");
          btn.type = "button";
          btn.addEventListener("click", async () => {
            errBox.hidden = true;
            btn.disabled = true;
            try {
              await api("DELETE", `/invites/${encodeURIComponent(inv.id)}`);
              openCollaborationModal();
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
  openModal("Pending Invitations", (body) => {
    const errBox = el("p", "modal-msg");
    errBox.hidden = true;
    const list = el("div", "modal-list");
    for (const inv of currentMe.invites) {
      const row = el("div", "modal-row");
      const meta = el("div", "modal-row-meta");
      meta.append(
        el("span", "modal-row-title", inv.name),
        el("span", "modal-row-sub", `Invited by ${inv.inviterName} · Role: ${inv.role}`),
      );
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
  applyScopeAttributes(me);
  refreshHeaderFromMe(me);

  $("ws-collab-btn").addEventListener("click", openCollaborationModal);
  $("ws-share-btn").addEventListener("click", openWorkspaceSettingsModal);
  $("ws-settings-btn").addEventListener("click", openWorkspaceSettingsModal);
  $("ws-invites-btn").addEventListener("click", openInvitesModal);

  const menuBtn = $("user-menu-btn");
  const dropdown = $("user-dropdown");
  const closeMenu = () => {
    dropdown.hidden = true;
    menuBtn.setAttribute("aria-expanded", "false");
  };
  menuBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    const opening = dropdown.hidden;
    dropdown.hidden = !opening;
    menuBtn.setAttribute("aria-expanded", String(opening));
  });
  document.addEventListener("click", closeMenu);

  dropdown.addEventListener("click", async (e) => {
    const btn = e.target.closest("button[data-action]");
    if (!btn) return;
    closeMenu();
    const act = btn.getAttribute("data-action");
    if (act === "user-settings") openUserSettingsModal();
    else if (act === "workspace-settings") openWorkspaceSettingsModal();
    else if (act === "collab") openCollaborationModal();
    else if (act === "logout") {
      await api("POST", "/logout").catch(() => {});
      location.reload();
    }
  });

  $("modal-close").addEventListener("click", () => $("ws-modal").close());
  $("ws-modal").addEventListener("click", (e) => {
    if (e.target === $("ws-modal")) $("ws-modal").close();
  });

  window.__voltcadOpenModal = (kind) => {
    if (kind === "user") openUserSettingsModal();
    else if (kind === "workspace") openWorkspaceSettingsModal();
    else if (kind === "collab") openCollaborationModal();
    else if (kind === "invites") openInvitesModal();
  };
}

// ---------------------------------------------------------------- Public Share Mode (/s/<slug>)

async function enterPublicShareMode(slug) {
  $("auth-checking").hidden = true;
  let pub;
  try {
    pub = await api("GET", `/public/${encodeURIComponent(slug)}?limit=30&offset=0`);
  } catch (err) {
    $("auth-login").hidden = false;
    showAuthError(err.message);
    return;
  }

  let signedIn = false;
  try {
    const me = await api("GET", "/me");
    signedIn = Boolean(me?.user?.id);
    applyScopeAttributes(me);
  } catch {
    signedIn = false;
  }

  document.documentElement.setAttribute("data-public-slug", slug);
  $("ws-bar").hidden = true;
  $("public-bar").hidden = false;
  $("pub-ws-title").textContent = pub.workspace.name;
  $("pub-owner-label").textContent = `by ${pub.workspace.ownerDisplayName}`;
  $("pub-vis-badge").textContent = pub.workspace.visibility === "public_edit" ? "PUBLIC EDIT" : "PUBLIC VIEW";

  const sel = $("pub-project-select");
  sel.replaceChildren();
  const items = pub.projects?.items || [];
  if (items.length === 0) {
    const o = document.createElement("option");
    o.value = "";
    o.textContent = "No projects yet";
    sel.append(o);
  } else {
    for (const p of items) {
      const o = document.createElement("option");
      o.value = p.id;
      o.textContent = p.name;
      sel.append(o);
    }
  }

  const forkBtn = $("pub-fork-btn");
  if (pub.workspace.allowPublicFork && items.length > 0) {
    forkBtn.hidden = false;
    forkBtn.textContent = signedIn ? "Copy to My Workspace" : "Sign in to Copy";
    forkBtn.onclick = async () => {
      if (!signedIn) {
        location.href = "/api/login";
        return;
      }
      const pid = sel.value;
      if (!pid) return;
      forkBtn.disabled = true;
      try {
        await api("POST", `/public/${encodeURIComponent(slug)}/fork/${encodeURIComponent(pid)}`, {});
        forkBtn.textContent = "Copied!";
        setTimeout(() => {
          forkBtn.textContent = "Copy to My Workspace";
          forkBtn.disabled = false;
        }, 1800);
      } catch (err) {
        openModal("Could not copy project", (body) => body.append(el("p", "modal-msg", err.message)));
        forkBtn.disabled = false;
      }
    };
  }

  $("auth-gate").hidden = true;
  $("app-shell").hidden = false;
  await bootWasm();

  if (items.length > 0 && window.__voltcadLoadPublicProject) {
    window.__voltcadLoadPublicProject(slug, items[0].id);
  }
  sel.onchange = () => {
    if (sel.value && window.__voltcadLoadPublicProject) {
      window.__voltcadLoadPublicProject(slug, sel.value);
    }
  };
}

// ---------------------------------------------------------------- WASM Boot with Streaming Progress

async function bootWasm() {
  if (wasmBooted) return;
  wasmBooted = true;
  const status = $("wasm-status");
  const fill = $("wasm-progress-fill");
  const probe = document.createElement("canvas");
  if (!probe.getContext("webgl2")) {
    status.textContent = "WebGL2 is required to run VoltCAD in this browser. Please enable hardware acceleration or use a modern browser.";
    const spin = $("wasm-loading").querySelector(".spinner");
    if (spin) spin.hidden = true;
    return;
  }
  try {
    const jsUrl = `/pkg/voltcad.js?v=${encodeURIComponent(BUILD_ID)}`;
    const wasmUrl = `/pkg/voltcad_bg.wasm?v=${encodeURIComponent(BUILD_ID)}`;
    const [{ default: init }, wasmResp] = await Promise.all([import(jsUrl), fetch(wasmUrl)]);

    if (!wasmResp.ok) throw new Error(`Failed to fetch engine (${wasmResp.status})`);

    const total = Number(wasmResp.headers.get("content-length") || 0);
    if (wasmResp.body && total > 0) {
      const reader = wasmResp.body.getReader();
      const chunks = [];
      let received = 0;
      while (true) {
        const { done, value } = await reader.read();
        if (done) break;
        chunks.push(value);
        received += value.byteLength;
        const pct = Math.min(100, Math.round((received / total) * 100));
        if (fill) fill.style.width = `${pct}%`;
        const mbDone = (received / 1_048_576).toFixed(1);
        const mbTotal = (total / 1_048_576).toFixed(1);
        status.textContent = `Loading VoltCAD engine… ${pct}% (${mbDone} / ${mbTotal} MB)`;
      }
      const bytes = new Uint8Array(received);
      let off = 0;
      for (const c of chunks) {
        bytes.set(c, off);
        off += c.byteLength;
      }
      status.textContent = "Starting VoltCAD…";
      await init({ module_or_path: bytes });
    } else {
      if (fill) fill.style.width = "65%";
      await init({ module_or_path: wasmResp });
    }
    $("wasm-loading").hidden = true;
  } catch (err) {
    wasmBooted = false;
    console.error("VoltCAD WASM failed to start:", err);
    status.textContent = `Failed to load VoltCAD engine: ${err?.message || err}`;
    const spin = $("wasm-loading").querySelector(".spinner");
    if (spin) spin.hidden = true;
  }
}

async function enterAuthenticatedApp(me) {
  setupBar(me);
  $("auth-gate").hidden = true;
  $("app-shell").hidden = false;
  await bootWasm();
}

async function main() {
  const host = window.location.hostname.toLowerCase();
  if (window.top !== window.self || !ALLOWED_HOSTS.has(host)) {
    $("auth-checking").hidden = true;
    showAuthError(`This page can only run directly on the official VoltCAD host (${OFFICIAL_URL}).`);
    return;
  }

  const shareMatch = window.location.pathname.match(/^\/s\/([A-Za-z0-9_-]{8,40})\/?$/);
  if (shareMatch) {
    await enterPublicShareMode(shareMatch[1]);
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
    applyScopeAttributes(me);
    if (!me.user.profileCompleted) {
      await showOnboarding(me);
      return;
    }
    await enterAuthenticatedApp(me);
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
