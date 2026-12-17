const MODULE_DEFS = [
  { key: "mouse", i18n: "mod_mouse" },
  { key: "keyboard", i18n: "mod_keyboard" },
  { key: "display", i18n: "mod_display" },
  { key: "power", i18n: "mod_power" },
  { key: "gaming_latency", i18n: "mod_gaming_latency" },
  { key: "visual_focus", i18n: "mod_visual_focus" },
  { key: "audio", i18n: "mod_audio" },
  { key: "network", i18n: "mod_network" },
  { key: "services", i18n: "mod_services" },
  { key: "game_configs", i18n: "mod_game_configs" },
  { key: "nvidia", i18n: "mod_nvidia" },
  { key: "startup", i18n: "mod_startup" },
];

const MODULE_LABEL_TO_KEY = {
  "Fare": "mouse",
  "Klavye": "keyboard",
  "Ekran": "display",
  "Güç": "power",
  "Gecikme": "gaming_latency",
  "Görsel": "visual_focus",
  "Ses": "audio",
  "Ağ": "network",
  "Servis": "services",
  "Oyun CFG": "game_configs",
  "NVIDIA": "nvidia",
  "Başlangıç": "startup",
};

const LOADING_CMDS = new Set([
  "create_profile",
  "apply_profile",
  "rollback",
  "refresh_system",
  "delete_profile",
  "toggle_visibility",
  "login_pat",
  "start_device_flow",
  "install_update",
]);

const MAX_PROFILES = 9;
let state = null;
let activeIdx = 0;
let activeView = "hub"; // "hub" | "detail"
let detailTab = "changed"; // "changed" | "all" | "games"
let selection = {};
let toastTimer = null;
let progressTimer = null;

function resetSelection() {
  selection = {};
  MODULE_DEFS.forEach(m => { selection[m.key] = true; });
}
resetSelection();

function setProgress(mode) {
  const track = document.getElementById("progressTrack");
  if (!track) return;
  clearTimeout(progressTimer);
  if (mode === "loading") {
    track.classList.remove("done");
    track.classList.add("active", "loading");
  } else if (mode === "done") {
    track.classList.remove("loading");
    track.classList.add("active", "done");
    progressTimer = setTimeout(() => {
      track.classList.remove("active", "done");
    }, 2000);
  } else {
    track.classList.remove("active", "loading", "done");
  }
}

function send(payload) {
  if (payload && LOADING_CMDS.has(payload.cmd)) {
    setProgress("loading");
  }
  if (window.ipc && window.ipc.postMessage) {
    window.ipc.postMessage(JSON.stringify(payload));
  }
}

function showToast(msg) {
  if (!msg) return;
  const el = document.getElementById("toast");
  el.textContent = msg;
  el.classList.add("show");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.remove("show"), 2600);
}

window.__onProgress = setProgress;
window.__onToast = showToast;
window.__onState = function(next) {
  state = next;
  setActiveLang(state.language);
  if (state.profiles.length === 0) {
    if (activeView === "detail") activeView = "hub";
    activeIdx = 0;
  } else if (activeIdx >= state.profiles.length) {
    activeIdx = state.profiles.length - 1;
  }
  render();
};

function render() {
  if (!state) return;

  const verEl = document.getElementById("appVersion");
  if (verEl && state.app_version) {
    verEl.textContent = `v${state.app_version}`;
  }

  const repoFooter = document.getElementById("repoFooterLink");
  if (repoFooter) {
    if (state.has_token && state.github_username) {
      repoFooter.textContent = `${state.github_username}/${state.github_repo_name}`;
      repoFooter.style.display = "inline-block";
    } else {
      repoFooter.style.display = "none";
    }
  }

  const welcomeEl = document.getElementById("welcomeScreen");
  const emptyEl = document.getElementById("emptyScreen");
  const hubEl = document.getElementById("hubScreen");
  const detailEl = document.getElementById("detailScreen");
  const bgLinden = document.getElementById("bgLinden");

  [welcomeEl, emptyEl, hubEl, detailEl].forEach(e => e.classList.remove("active"));

  if (state.screen === "welcome") {
    welcomeEl.classList.add("active");
    bgLinden.classList.remove("subtle");
    if (state.device_code) {
      document.getElementById("choiceRow").style.display = "none";
      document.getElementById("devicePanel").classList.add("active");
      document.getElementById("deviceCodeText").textContent = state.device_code;
    } else {
      document.getElementById("choiceRow").style.display = "grid";
      document.getElementById("devicePanel").classList.remove("active");
    }
    return;
  }

  if (state.profiles.length === 0) {
    emptyEl.classList.add("active");
    bgLinden.classList.remove("subtle");
    const note = document.getElementById("emptyNote");
    const links = document.getElementById("emptyLinks");
    if (state.has_token) {
      note.textContent = t("empty_note_github");
      links.innerHTML = "";
    } else {
      note.textContent = t("empty_note_guest");
      links.innerHTML = `<button class="text-link" onclick="send({cmd:'show_welcome'})">${escapeHtml(t("empty_connect_github"))}</button>`;
    }
    renderGitHubOverlay();
    return;
  }

  if (activeView === "detail") {
    detailEl.classList.add("active");
    bgLinden.classList.add("subtle");
    renderDetail();
  } else {
    hubEl.classList.add("active");
    bgLinden.classList.remove("subtle");
    renderHub();
  }

  renderGitHubOverlay();
  renderSettingsOverlay();
  renderRollbackOverlay();
}

function renderHub() {
  const list = document.getElementById("hubList");
  list.classList.remove("grid-1", "grid-2", "grid-3", "grid-6", "grid-9");
  const n = state.profiles.length;
  if (n <= 1) list.classList.add("grid-1");
  else if (n === 2) list.classList.add("grid-2");
  else if (n === 3) list.classList.add("grid-3");
  else if (n <= 6) list.classList.add("grid-6");
  else list.classList.add("grid-9");

  document.getElementById("hubNewBtn").disabled = n >= MAX_PROFILES;
  document.getElementById("hubLimit").textContent = `${n} / ${MAX_PROFILES}`;
  document.getElementById("rollbackBtn").style.display = state.has_rollback ? "inline-flex" : "none";

  const ghBtn = document.getElementById("cornerGhBtn");
  ghBtn.textContent = state.has_token && state.github_username
    ? `@${state.github_username} · ${state.github_repo_private ? "Private" : "Public"}`
    : t("hub_connect_github");

  const updBtn = document.getElementById("updateBtn");
  if (updBtn) {
    if (state.available_update) {
      updBtn.textContent = `v${state.available_update.latest_version} ↑`;
      updBtn.style.display = "inline-flex";
    } else {
      updBtn.style.display = "none";
    }
  }

  list.innerHTML = state.profiles.map((p, idx) => {
    const meta = p.diff_count > 0 ? t("hub_diff_count", { n: p.diff_count }) : t("hub_same");
    return `
      <div class="hub-row">
        <button class="hub-name-btn" onclick="openDetail(${idx})">
          <span class="hub-name">${escapeHtml(p.name)}</span>
          <span class="hub-meta">${escapeHtml(meta)}</span>
        </button>
      </div>
    `;
  }).join("");
}

function openDetail(idx) {
  activeIdx = idx;
  activeView = "detail";
  detailTab = "changed";
  resetSelection();
  render();
}

function goHub() {
  activeView = "hub";
  render();
}

function openGameDirByIdx(idx) {
  const p = state && state.profiles[activeIdx];
  const g = p && p.games && p.games[idx];
  if (g && g.resolved_path) {
    send({ cmd: "open_game_dir", path: g.resolved_path });
  }
}

function copyLaunchOptionsByIdx(idx) {
  const p = state && state.profiles[activeIdx];
  const g = p && p.games && p.games[idx];
  if (g && g.launch_options && navigator.clipboard) {
    navigator.clipboard.writeText(g.launch_options);
    showToast(t("toast_code_copied"));
  }
}

function renderDetail() {
  const p = state.profiles[activeIdx];
  if (!p) { goHub(); return; }

  document.getElementById("activeTitle").textContent = p.name;
  document.getElementById("activeSub").textContent = p.subtitle || t("detail_default_sub");

  const chips = document.getElementById("moduleChips");
  const anySelected = MODULE_DEFS.some(m => p.available[m.key] && selection[m.key]);
  chips.innerHTML = MODULE_DEFS.map(m => {
    const avail = !!p.available[m.key];
    const on = avail && !!selection[m.key];
    return `<button class="chip ${on ? "on" : ""} ${!avail ? "disabled" : ""}" data-mod="${m.key}" ${!avail ? "disabled" : ""} onclick="toggleMod('${m.key}')">${escapeHtml(t(m.i18n))}</button>`;
  }).join("");

  const q = document.getElementById("searchInput").value.trim().toLowerCase();
  const visible = p.diffs.filter(d => selection[MODULE_LABEL_TO_KEY[d.module] || "mouse"]);
  const changedCount = visible.filter(d => d.changed).length;
  const games = p.games || [];

  document.getElementById("tabChanged").textContent = t("detail_tab_changed", { n: changedCount });
  document.getElementById("tabAll").textContent = t("detail_tab_all", { n: visible.length });
  document.getElementById("tabGames").textContent = t("detail_tab_games", { n: games.length });
  document.getElementById("tabChanged").classList.toggle("active", detailTab === "changed");
  document.getElementById("tabAll").classList.toggle("active", detailTab === "all");
  document.getElementById("tabGames").classList.toggle("active", detailTab === "games");

  const applyBtn = document.getElementById("applyBtn");
  applyBtn.disabled = !anySelected;
  applyBtn.textContent = changedCount > 0 ? t("detail_apply_n", { n: changedCount }) : t("detail_apply");

  requestAnimationFrame(() => drawBusLines(p));

  const list = document.getElementById("diffList");

  if (detailTab === "games") {
    const filteredGames = games.filter(g =>
      !q || g.display_name.toLowerCase().includes(q) ||
      g.file_names.some(f => f.toLowerCase().includes(q))
    );
    if (filteredGames.length === 0) {
      list.innerHTML = `<div style="padding:36px; text-align:center; color:var(--faint); font-size:12px;">${escapeHtml(t("detail_no_games"))}</div>`;
      return;
    }
    list.innerHTML = filteredGames.map(g => {
      const filesStr = g.file_names.slice(0, 5).join(", ") + (g.file_names.length > 5 ? "…" : "");
      const statusStr = g.diff_files > 0 ? t("detail_game_diff", { n: g.diff_files }) : t("hub_same");
      const origIdx = games.indexOf(g);
      const openBtn = g.resolved_path
        ? `<button class="btn btn-quiet" onclick="openGameDirByIdx(${origIdx})">${escapeHtml(t("detail_open_folder"))}</button>`
        : "";
      const launchRow = g.launch_options
        ? `<button class="launch-opts-btn" onclick="copyLaunchOptionsByIdx(${origIdx})" title="${escapeHtml(t("device_copy_hint"))}"><span class="launch-opts-code">${escapeHtml(g.launch_options)}</span><svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="13" height="13" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg></button>`
        : "";
      return `
        <div class="game-row">
          <div class="game-info">
            <div class="game-name">${escapeHtml(g.display_name)}</div>
            <div class="game-files">${escapeHtml(t("detail_game_files", { n: g.file_count }))} · ${escapeHtml(filesStr)}</div>
            ${launchRow}
          </div>
          <div class="game-actions">
            <span class="diff-val"><span class="${g.diff_files > 0 ? "val-new" : "val-same"}">${escapeHtml(statusStr)}</span></span>
            ${openBtn}
          </div>
        </div>
      `;
    }).join("");
    return;
  }

  const rows = visible
    .filter(d => detailTab !== "changed" || d.changed)
    .filter(d => {
      if (!q) return true;
      const modLoc = translateModuleName(d.module).toLowerCase();
      return modLoc.includes(q) || d.module.toLowerCase().includes(q) || d.field.toLowerCase().includes(q);
    });

  if (rows.length === 0) {
    const msg = detailTab === "changed" && changedCount === 0 ? t("detail_same_system") : t("detail_no_match");
    list.innerHTML = `<div style="padding:36px; text-align:center; color:var(--faint); font-size:12px;">${escapeHtml(msg)}</div>`;
    return;
  }

  list.innerHTML = rows.map(r => `
    <div class="diff-row">
      <span class="diff-cat">${escapeHtml(translateModuleName(r.module))}</span>
      <span class="diff-field">${escapeHtml(translateDiffField(r.field))}</span>
      <div class="diff-val">
        <span class="val-old">${escapeHtml(translateDiffValue(r.current))}</span>
        <span class="val-old">→</span>
        <span class="${r.changed ? "val-new" : "val-same"}">${escapeHtml(translateDiffValue(r.target))}</span>
      </div>
    </div>
  `).join("");
}

function toggleMod(key) {
  selection[key] = !selection[key];
  renderDetail();
}

function drawBusLines(profile) {
  const svg = document.getElementById("busSvg");
  const busBottom = document.getElementById("busBottom");
  const applyBtn = document.getElementById("applyBtn");
  const chips = Array.from(document.querySelectorAll("#moduleChips .chip"));
  if (!svg || !busBottom || !applyBtn || chips.length === 0) return;

  const baseRect = busBottom.getBoundingClientRect();
  const btnRect = applyBtn.getBoundingClientRect();
  if (baseRect.width <= 0) return;

  const busY = Math.round(btnRect.top - baseRect.top + btnRect.height / 2);
  const endX = Math.round(btnRect.left - baseRect.left);

  const nodes = chips.map(el => {
    const r = el.getBoundingClientRect();
    const key = el.dataset.mod;
    return {
      x: Math.round(r.left - baseRect.left + r.width / 2),
      active: !!profile.available[key] && !!selection[key],
    };
  });

  const radius = Math.min(12, Math.max(6, busY - 4));
  const parts = [];

  nodes.filter(n => !n.active).forEach(n => {
    const rx = Math.min(radius, Math.max(0, endX - n.x));
    const d = `M ${n.x} 0 L ${n.x} ${busY - rx} Q ${n.x} ${busY} ${n.x + rx} ${busY} L ${endX} ${busY}`;
    parts.push(`<path d="${d}" fill="none" stroke="#222222" stroke-width="1" stroke-linecap="round" />`);
  });

  nodes.filter(n => n.active).forEach(n => {
    const rx = Math.min(radius, Math.max(0, endX - n.x));
    const d = `M ${n.x} 0 L ${n.x} ${busY - rx} Q ${n.x} ${busY} ${n.x + rx} ${busY} L ${endX} ${busY}`;
    parts.push(`<path d="${d}" fill="none" stroke="#e4e4e4" stroke-width="1.3" stroke-linecap="round" />`);
  });

  svg.innerHTML = parts.join("");
}

function setDetailTab(tab) {
  detailTab = tab;
  renderDetail();
}

function createFirstProfile() {
  const inp = document.getElementById("firstProfileName");
  send({ cmd: "create_profile", name: inp.value.trim(), dpi: null, hz: null });
  inp.value = "";
}

function openCreateOverlay() {
  if (state.profiles.length >= MAX_PROFILES) {
    showToast(t("toast_max_profiles"));
    return;
  }
  document.getElementById("cName").value = "";
  document.getElementById("cDpi").value = "";
  document.getElementById("cHz").value = "";
  openOverlay("createOverlay");
}

function confirmCreate() {
  const name = document.getElementById("cName").value.trim();
  if (!name) return;
  const dpi = parseInt(document.getElementById("cDpi").value, 10) || null;
  const hz = parseInt(document.getElementById("cHz").value, 10) || null;
  closeOverlays();
  send({ cmd: "create_profile", name, dpi, hz });
}

function openDeleteOverlay() {
  const p = state.profiles[activeIdx];
  document.getElementById("deleteTitle").textContent = t("delete_title", { name: p.name });
  openOverlay("deleteOverlay");
}

function confirmDelete() {
  const p = state.profiles[activeIdx];
  closeOverlays();
  activeView = "hub";
  send({ cmd: "delete_profile", name: p.name });
}

function applyDetailProfile() {
  send({ cmd: "apply_profile", index: activeIdx, selection });
}

function renderGitHubOverlay() {
  const el = document.getElementById("ghOverlayAccount");
  if (!state) return;
  if (state.has_token && state.github_username) {
    const visBadge = state.github_repo_private ? "Private" : "Public";
    const visAction = state.github_repo_private ? t("gh_make_public") : t("gh_make_private");
    el.innerHTML = `
      <div class="gh-repo-row">
        <span class="gh-repo-name">${escapeHtml(state.github_username)}/${escapeHtml(state.github_repo_name)}</span>
        <span class="gh-repo-badge">${visBadge}</span>
      </div>
      <div class="overlay-actions" style="justify-content:space-between; margin-top:12px;">
        <button class="btn btn-danger" onclick="send({cmd:'logout_github'})">${escapeHtml(t("gh_logout"))}</button>
        <div style="display:flex; gap:8px;">
          <button class="btn" onclick="send({cmd:'toggle_visibility'})">${escapeHtml(visAction)}</button>
          <button class="btn btn-primary" onclick="closeOverlays()">${escapeHtml(t("btn_close"))}</button>
        </div>
      </div>
    `;
  } else {
    el.innerHTML = `
      <div style="display:flex; gap:8px;">
        <button class="btn btn-primary" onclick="closeOverlays(); send({cmd:'start_device_flow'})">${escapeHtml(t("welcome_github"))}</button>
        <input class="input" id="patInput" type="password" style="flex:1" placeholder="${escapeHtml(t("gh_pat_placeholder"))}" />
        <button class="btn" onclick="loginPat()">${escapeHtml(t("gh_login"))}</button>
      </div>
      <div class="overlay-actions" style="margin-top:12px;">
        <button class="btn" onclick="closeOverlays()">${escapeHtml(t("btn_close"))}</button>
      </div>
    `;
  }
}

function loginPat() {
  const inp = document.getElementById("patInput");
  if (!inp || !inp.value.trim()) return;
  const token = inp.value.trim();
  inp.value = "";
  closeOverlays();
  send({ cmd: "login_pat", token });
}

function openSettingsOverlay() {
  renderSettingsOverlay();
  openOverlay("settingsOverlay");
}

function renderSettingsOverlay() {
  if (!state) return;

  const langSel = document.getElementById("langSelect");
  if (langSel) {
    langSel.innerHTML = I18N_LANGUAGES.map(l =>
      `<option value="${escapeHtml(l.code)}">${escapeHtml(l.label)}</option>`
    ).join("");
    langSel.value = state.language || "auto";
  }

  document.getElementById("vaultPathInput").value = state.custom_vault_path || "";

  const steamField = document.getElementById("steamSettingsField");
  const steamDivider = document.getElementById("steamSettingsDivider");
  const users = state.steam_users || [];
  if (users.length > 0) {
    steamField.style.display = "flex";
    steamDivider.style.display = "block";
    const sel = document.getElementById("steamUserSelect");
    const pref = state.preferred_steam_id3 || "";
    sel.innerHTML = `<option value="">${escapeHtml(t("settings_steam_auto"))}</option>` + users.map(u => {
      const tag = u.most_recent ? t("settings_steam_active_tag") : "";
      return `<option value="${escapeHtml(u.steam_id3)}">${escapeHtml(u.persona_name)}${escapeHtml(tag)}</option>`;
    }).join("");
    sel.value = pref;

    const allBtn = document.getElementById("applyAllSteamBtn");
    const allOn = !!state.apply_to_all_steam_users;
    allBtn.classList.toggle("on", allOn);
    allBtn.textContent = allOn ? t("toggle_on") : t("toggle_off");
  } else {
    steamField.style.display = "none";
    steamDivider.style.display = "none";
  }

  const list = document.getElementById("customGamesList");
  list.innerHTML = (state.custom_games || []).map((g, i) => `
    <div class="custom-game-row">
      <span><strong>${escapeHtml(g.name)}</strong> <span style="color:var(--faint)">${escapeHtml(g.path)}</span></span>
      <button class="btn btn-quiet" onclick="send({cmd:'remove_custom_game', index:${i}})">${escapeHtml(t("btn_remove"))}</button>
    </div>
  `).join("");
}

function saveLanguage() {
  const val = document.getElementById("langSelect").value;
  send({ cmd: "set_language", language: val });
}

function saveSteamUser() {
  const val = document.getElementById("steamUserSelect").value.trim();
  send({ cmd: "set_steam_user", steam_id3: val || null });
}

function toggleApplyAllSteamUsers() {
  const next = !(state && state.apply_to_all_steam_users);
  send({ cmd: "set_apply_all_steam_users", enabled: next });
}

function saveVaultPath() {
  send({ cmd: "set_vault_path", path: document.getElementById("vaultPathInput").value.trim() });
}

function addCustomGame() {
  const name = document.getElementById("cgName").value.trim();
  const path = document.getElementById("cgPath").value.trim();
  if (!name || !path) return;
  document.getElementById("cgName").value = "";
  document.getElementById("cgPath").value = "";
  send({ cmd: "add_custom_game", name, path });
}

function openRollbackOverlay() {
  renderRollbackOverlay();
  openOverlay("rollbackOverlay");
}

function formatRollbackTime(iso) {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString(undefined, {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function renderRollbackOverlay() {
  const list = document.getElementById("rollbackList");
  if (!list || !state) return;
  const snaps = state.rollback_snapshots || [];
  if (snaps.length === 0) {
    list.innerHTML = "";
    return;
  }
  list.innerHTML = snaps.map((s, idx) => `
    <div class="rollback-row">
      <div class="rollback-info">
        <div class="rollback-label">${escapeHtml(s.label)}</div>
        <div class="rollback-time">${escapeHtml(formatRollbackTime(s.created_at))}</div>
      </div>
      <button class="btn ${idx === 0 ? "btn-primary" : ""}" onclick="confirmRollback(${idx})">${escapeHtml(t("hub_rollback"))}</button>
    </div>
  `).join("");
}

function confirmRollback(idx) {
  const snaps = (state && state.rollback_snapshots) || [];
  const snap = snaps[idx];
  closeOverlays();
  if (snap && snap.id) {
    send({ cmd: "rollback", id: snap.id });
  } else {
    send({ cmd: "rollback" });
  }
}

function copyDeviceCode() {
  if (!state || !state.device_code) return;
  navigator.clipboard && navigator.clipboard.writeText(state.device_code);
  showToast(t("toast_code_copied"));
}

function openOverlay(id) {
  closeOverlays();
  document.getElementById(id).classList.add("open");
}

function closeOverlays() {
  document.querySelectorAll(".overlay").forEach(o => o.classList.remove("open"));
}

function escapeHtml(s) {
  return String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

window.addEventListener("DOMContentLoaded", () => {
  setActiveLang("auto");
  send({ cmd: "ready" });
});
