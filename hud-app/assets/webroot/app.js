// Secreto Space Console - Controller logic v0.1.12-ui30
(function () {
  "use strict";

  // Inject Native Bridge to window.ksu shim if running in Secreto Space APK
  if (window._nativeBridge) {
    window.ksu = {
      exec: async function (cmd) {
        try {
          const res = window._nativeBridge.exec(cmd);
          return { errno: 0, stdout: res || "", stderr: "" };
        } catch (e) {
          return { errno: -1, stdout: "", stderr: String(e) };
        }
      },
    };
  }

  // Elements: Hero & Telemetry
  const stateDot = document.getElementById("state-dot");
  const stateLabel = document.getElementById("state-label");
  const heroGame = document.getElementById("hero-game");
  const heroTemp = document.getElementById("hero-temp");
  const heroGpuClk = document.getElementById("hero-gpu-clk");
  const heroCpuClk = document.getElementById("hero-cpu-clk");
  const heroStutterGov = document.getElementById("hero-stutter-gov");
  const radialCpuFill = document.getElementById("radial-cpu-fill");
  const radialGpuFill = document.getElementById("radial-gpu-fill");
  const heroGpuLoadSub = document.getElementById("hero-gpu-load-sub");
  const heroPresetTag = document.getElementById("hero-preset-tag");
  const btnQuickBypass = document.getElementById("btn-quick-bypass");
  const btnQuickDnd = document.getElementById("btn-quick-dnd");
  const btnQuickGosWeb = document.getElementById("btn-quick-gos-web");
  const lblQuickBypass = document.getElementById("lbl-quick-bypass");
  const lblQuickDnd = document.getElementById("lbl-quick-dnd");
  const lblQuickGosWeb = document.getElementById("lbl-quick-gos-web");
  const presetSegmentBtns = document.querySelectorAll(".preset-segment-btn[data-preset]");
  const presetDescEl = document.getElementById("preset-desc");
  const presetFpsBadge = document.getElementById("preset-fps-badge");
  const presetSmartCeiling = document.getElementById("preset-smart-ceiling");
  const gpuBusyFill = document.getElementById("gpu-busy-fill");
  const gpuBusyText = document.getElementById("gpu-busy-text");
  const gpuMinText = document.getElementById("gpu-min-text");
  const tempLittle = document.getElementById("temp-little");
  const tempGpu = document.getElementById("temp-gpu");
  const daemonUptime = document.getElementById("daemon-uptime");
  const snapshotStatus = document.getElementById("snapshot-status");
  const daemonStatus = document.getElementById("daemon-status");
  const frametimeCanvas = document.getElementById("frametime-canvas");
  const fpsLiveLabel = document.getElementById("fps-live-label");
  const fpsFtLabel = document.getElementById("fps-ft-label");

  // Elements: Session
  const sessionBadge = document.getElementById("session-badge");
  const sessionDuration = document.getElementById("session-duration");
  const sessionSlept = document.getElementById("session-slept");
  const sessionAvgFps = document.getElementById("session-avg-fps");
  const sessionP1 = document.getElementById("session-p1");
  const sessionJank = document.getElementById("session-jank");
  const sessionPeak = document.getElementById("session-peak");
  const sessionLast = document.getElementById("session-last");
  const btnSessionWake = document.getElementById("btn-session-wake");
  const btnSessionEnd = document.getElementById("btn-session-end");
  const btnSessionExport = document.getElementById("btn-session-export");
  const sleepBadge = document.getElementById("sleep-badge");
  const sleepDesc = document.getElementById("sleep-desc");
  const btnSleepToggle = document.getElementById("btn-sleep-toggle");
  const sleepWhitelistInput = document.getElementById("sleep-whitelist-input");
  const btnSleepSave = document.getElementById("btn-sleep-save");

  // Elements: Network
  const netIface = document.getElementById("net-iface");
  const netCcBadge = document.getElementById("net-cc-text");

  // Elements: Game Library
  const gamesContainer = document.getElementById("games-container");
  const gamesCarouselView = document.getElementById("games-carousel-view");
  const carouselStage = document.getElementById("carousel-stage");
  const carouselDots = document.getElementById("carousel-dots");
  const carouselHero = document.getElementById("carousel-hero");
  const carouselHeroTitle = document.getElementById("carousel-hero-title");
  const carouselHeroSub = document.getElementById("carousel-hero-sub");
  const carouselHeroPreset = document.getElementById("carousel-hero-preset");
  const carouselHeroPlay = document.getElementById("carousel-hero-play");
  const carouselHeroTune = document.getElementById("carousel-hero-tune");
  const btnViewToggle = document.getElementById("btn-view-toggle");
  const btnScanGames = document.getElementById("btn-scan-games");
  const btnToggleAddDrawer = document.getElementById("btn-toggle-add-drawer");
  const addGameModal = document.getElementById("add-game-modal");
  const installedAppsSelect = document.getElementById("installed-apps-select");
  const customPkgInput = document.getElementById("custom-pkg-input");
  const btnSubmitAddGame = document.getElementById("btn-submit-add-game");
  const btnCancelAddGame = document.getElementById("btn-cancel-add-game");

  // Toast notification helper
  let toastTimer = null;
  function showToast(msg) {
    const toast = document.getElementById("toast");
    if (!toast) return;
    toast.classList.remove("toast-notice");
    toast.textContent = msg;
    toast.classList.remove("hidden");
    // Force reflow then show
    void toast.offsetWidth;
    toast.classList.add("show");
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toast.classList.remove("show");
      setTimeout(() => toast.classList.add("hidden"), 300);
    }, 3000);
  }

  // Dipanggil daemon/bridge saat preset ESPORTS diturunkan otomatis.
  // Notice sengaja persisten sampai ditutup, bukan toast 3 detik.
  function showPresetDegraded(pkg) {
    const toast = document.getElementById("toast");
    if (!toast) return;
    if (toastTimer) {
      clearTimeout(toastTimer);
      toastTimer = null;
    }
    toast.className = "toast toast-notice";
    toast.innerHTML =
      '<span class="toast-notice-text">ESPORTS otomatis diturunkan ke PERFORMANCE untuk ' +
      escapeHtml(pkg || "game") +
      " karena sesi sebelumnya tidak tertutup bersih.</span>" +
      '<button type="button" class="toast-notice-close" aria-label="Tutup">&#10005;</button>';
    const closeBtn = toast.querySelector(".toast-notice-close");
    if (closeBtn) {
      closeBtn.addEventListener("click", () => {
        toast.classList.remove("show");
        setTimeout(() => {
          toast.className = "toast hidden";
          toast.textContent = "";
        }, 300);
      });
    }
    void toast.offsetWidth;
    toast.classList.add("show");
  }
  window.showPresetDegraded = showPresetDegraded;

  // Local development preview only. It never runs in the APK/production WebUI.
  const previewAllowed = location.hostname === "localhost" || location.hostname === "127.0.0.1";
  const previewParams = new URLSearchParams(location.search);
  const previewMode = previewAllowed && previewParams.has("preview");
  const previewState = (previewParams.get("state") || "").toUpperCase();

  // State
  let allGames = [];
  let installedApps = [];
  let currentForegroundPkg = "";
  let gamesViewMode = "grid";        // "grid" | "carousel"
  let carouselIndex = 0;
  let carouselFiltered = [];
  const frametimeHistory = [];
  const MAX_FRAMETIME_POINTS = 45;
  let lastGraphFps = null;
  let lastActiveCardPkg = null;

  function renderFrametimeGraph(fps) {
    if (!frametimeCanvas) return;
    // Keep the history moving, but avoid a full canvas redraw when the
    // telemetry value did not change. This is common while a game is idle.
    if (lastGraphFps === fps) return;
    const ctx = frametimeCanvas.getContext("2d");
    if (!ctx) return;
    lastGraphFps = fps;

    const ft = fps > 0 ? 1000 / fps : 0;
    frametimeHistory.push(ft);
    if (frametimeHistory.length > MAX_FRAMETIME_POINTS) {
      frametimeHistory.shift();
    }

    if (fpsLiveLabel) {
      fpsLiveLabel.textContent = fps > 0 ? `${fps.toFixed(1)} FPS` : "0.0 FPS";
    }
    if (fpsFtLabel) {
      fpsFtLabel.textContent = fps > 0 ? `${ft.toFixed(1)} ms frametime` : "-- ms frametime";
    }

    const dpr = window.devicePixelRatio || 1;
    const rect = frametimeCanvas.getBoundingClientRect();
    const w = rect.width || 320;
    const h = 60;

    if (frametimeCanvas.width !== Math.floor(w * dpr) || frametimeCanvas.height !== Math.floor(h * dpr)) {
      frametimeCanvas.width = Math.floor(w * dpr);
      frametimeCanvas.height = Math.floor(h * dpr);
    }

    ctx.save();
    ctx.scale(dpr, dpr);
    ctx.clearRect(0, 0, w, h);

    // 16.6ms Target line (60 FPS)
    const maxMs = 50;
    const targetY = h - (16.66 / maxMs) * (h - 10);

    ctx.strokeStyle = "rgba(0, 230, 118, 0.4)";
    ctx.lineWidth = 1;
    ctx.setLineDash([4, 4]);
    ctx.beginPath();
    ctx.moveTo(0, targetY);
    ctx.lineTo(w, targetY);
    ctx.stroke();
    ctx.setLineDash([]);

    if (frametimeHistory.length < 2) {
      ctx.restore();
      return;
    }

    const step = w / (MAX_FRAMETIME_POINTS - 1);
    const startX = w - (frametimeHistory.length - 1) * step;

    // Fill area under graph
    ctx.beginPath();
    frametimeHistory.forEach((val, idx) => {
      const clamped = Math.min(maxMs, Math.max(0, val));
      const y = h - (clamped / maxMs) * (h - 10);
      const x = startX + idx * step;
      if (idx === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    });
    ctx.lineTo(w, h);
    ctx.lineTo(startX, h);
    ctx.closePath();
    const grad = ctx.createLinearGradient(0, 0, 0, h);
    grad.addColorStop(0, "rgba(0, 229, 255, 0.22)");
    grad.addColorStop(1, "rgba(0, 229, 255, 0.0)");
    ctx.fillStyle = grad;
    ctx.fill();

    // Line stroke
    ctx.beginPath();
    frametimeHistory.forEach((val, idx) => {
      const clamped = Math.min(maxMs, Math.max(0, val));
      const y = h - (clamped / maxMs) * (h - 10);
      const x = startX + idx * step;
      if (idx === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    });
    ctx.strokeStyle = "#00e5ff";
    ctx.lineWidth = 1.5;
    ctx.stroke();

    ctx.restore();
  }

  // Tab switching
  const tabs = document.querySelectorAll(".nav-tab");
  const panels = document.querySelectorAll(".tab-panel");

  tabs.forEach((tab) => {
    tab.addEventListener("click", () => {
      tabs.forEach((t) => {
        t.classList.remove("active");
        t.setAttribute("aria-selected", "false");
      });
      panels.forEach((p) => p.classList.remove("active"));

      tab.classList.add("active");
      tab.setAttribute("aria-selected", "true");
      const target = document.getElementById(tab.dataset.tab);
      if (target) {
        target.classList.add("active");
        if (tab.dataset.tab === "tab-games") {
          loadGames();
        }
        if (tab.dataset.tab === "tab-policy") {
          // Ping hanya jalan saat user menekan "Test all", tidak otomatis saat tab dibuka.
          refreshSleepSettings();
        }
        if (tab.dataset.tab === "tab-system") {
          loadProbe();
          loadHarmony(false);
          loadHarmonyMode();
          loadHarmonySync();
          loadHarmonyRecommendations();
        }
      }
    });
  });

  // Shell command executor with KernelSU detection
  async function execCmd(cmd) {
    if (window.ksu && typeof window.ksu.exec === "function") {
      try {
        const res = await window.ksu.exec(cmd);
        if (res && typeof res === "object" && typeof res.stdout === "string") {
          return res.stdout.trim();
        }
        if (typeof res === "string") {
          return res.trim();
        }
        return res;
      } catch (e) {
        console.error("ksu.exec error:", e);
      }
    }
    // Fallback or demo mode: log
    console.log("[Demo Exec]", cmd);
    return null;
  }

  let ipcSeq = 0;
  // Reply JSON dari daemon, atau null bila daemon offline / balasannya bukan JSON.
  function parseCmdResult(raw) {
    if (!raw) return null;
    if (typeof raw === "object") return raw;
    if (typeof raw !== "string") return null;
    try {
      const j = JSON.parse(raw);
      return j && typeof j === "object" ? j : null;
    } catch (e) {
      return null;
    }
  }

  // Command baru dianggap sukses bila daemon eksplisit membalas status "ok".
  function cmdSucceeded(raw) {
    const j = parseCmdResult(raw);
    return !!(j && String(j.status || "").toLowerCase() === "ok");
  }

  function cmdErrorMessage(raw, fallback) {
    const j = parseCmdResult(raw);
    if (j && j.message && String(j.message).trim()) return String(j.message).trim();
    return fallback || "Daemon tidak merespons.";
  }

  function sendSocketCmd(cmd) {
    if (window._nativeBridge && typeof window._nativeBridge.sendSocketAsync === "function") {
      return new Promise((resolve) => {
        // Capture the slot number. Using the mutable counter inside the
        // callback deleted a newer request's slot and made its response fail
        // with "__secretoIpc[N] is not a function".
        const id = ++ipcSeq;
        const callback = `window.__secretoIpc[${id}]`;
        window.__secretoIpc = window.__secretoIpc || {};
        let settled = false;
        const finish = (value) => {
          if (settled) return;
          settled = true;
          clearTimeout(timer);
          try { delete window.__secretoIpc[id]; } catch (e) {}
          resolve(value || null);
        };
        window.__secretoIpc[id] = finish;
        // A reply that never arrives must not leave the caller hanging forever.
        const timer = setTimeout(() => finish(null), 8000);
        try {
          window._nativeBridge.sendSocketAsync(cmd, callback);
        } catch (e) {
          console.error("sendSocketAsync invoke error:", e);
          finish(null);
        }
      });
    }
    if (window._nativeBridge && typeof window._nativeBridge.sendSocket === "function") {
      return Promise.resolve(window._nativeBridge.sendSocket(cmd) || null);
    }
    const shell = `printf "${cmd}\\n" | nc -U /data/local/tmp/secreto.sock 2>/dev/null`;
    return execCmd(shell);
  }

  // Update UI with snapshot data
  function displayGameName(pkg) {
    if (!pkg) return "Desktop / Idle";
    const known = allGames.find((g) => g.pkg === pkg);
    return known && known.name ? known.name : pkg;
  }

  let lastSessionReport = null;
  let sleepEnabled = true;
  let sleepCandidateCount = 0;

  function formatDuration(totalSeconds) {
    const sec = Math.max(0, Math.round(totalSeconds || 0));
    if (sec < 60) return `${sec}s`;
    const m = Math.floor(sec / 60);
    const s = sec % 60;
    if (m < 60) return `${m}m ${s}s`;
    return `${Math.floor(m / 60)}h ${m % 60}m`;
  }

  let currentSession = {};

  function renderSession(sess, sleeping) {
    const active = !!sess.active;
    currentSession = sess || {};
    const recording = !!currentSession.recording;
    if (btnSessionExport) {
      btnSessionExport.classList.toggle("hidden", !active);
      btnSessionExport.textContent = recording ? "Export now" : "Start recording";
      btnSessionExport.disabled = !active;
      btnSessionExport.title = recording
        ? "Stop recording and write the summary JSON"
        : "Start a new recording segment";
    }
    const sessionStatusDot = document.getElementById("session-status-dot");
    const sessionMiniCover = document.getElementById("session-mini-cover");
    const sessionGameTitle = document.getElementById("session-title");

    if (sessionBadge) {
      sessionBadge.textContent = active ? "ACTIVE SESSION" : "STANDBY READY";
      sessionBadge.className = active ? "session-status-badge active" : "session-status-badge";
    }
    if (sessionStatusDot) {
      sessionStatusDot.className = active ? "session-status-dot active" : "session-status-dot";
    }
    if (sessionDuration) {
      sessionDuration.textContent = active ? "Elapsed: " + formatDuration(sess.elapsed_s) : "Elapsed: 00:00:00";
    }
    if (sessionGameTitle) {
      sessionGameTitle.textContent = active ? displayGameName(sess.pkg) : "No active session";
    }
    if (sessionMiniCover) {
      if (active && sess.pkg) {
        sessionMiniCover.style.setProperty("--tile-hue", charSumHue(sess.pkg));
        sessionMiniCover.classList.remove("idle");
      } else {
        sessionMiniCover.classList.add("idle");
      }
    }
    const sleptCount = active ? (sess.slept_apps || 0) : (sleeping ? sleeping.length : 0);
    if (sessionSlept) sessionSlept.value = String(sleptCount);
    if (sessionAvgFps) {
      sessionAvgFps.textContent = sess.avg_fps != null ? String(sess.avg_fps) : "--";
    }
    if (sessionP1) {
      sessionP1.textContent = sess.p1_low != null ? String(sess.p1_low) : "--";
    }
    if (sessionJank) {
      sessionJank.textContent = sess.jank_pct != null ? (sess.jank_pct + "%") : "--";
    }
    if (sessionPeak) {
      const peak = active ? sess.max_temp_c : (lastSessionReport?.max_temp_c ?? null);
      sessionPeak.textContent = peak != null ? (Math.round(peak) + "Â°C") : "--";
    }
    if (sessionLast) {
      if (active) {
        const rec = sess.recording
          ? `Recording ${sess.sample_rows || 0} samples.`
          : "Recording stopped; export when ready.";
        sessionLast.textContent = `Running ${displayGameName(sess.pkg)} on ${sess.preset || "preset"}. ${sleptCount} apps asleep. ${rec}`;
      } else if (lastSessionReport) {
        const r = lastSessionReport;
        const avg = r.avg_fps != null ? `${r.avg_fps} FPS avg` : "no FPS data";
        const jank = r.jank_pct != null ? `${r.jank_pct}% jank` : "no frame data";
        const thermal = r.throttle_events ? ` Â· ${r.throttle_events} thermal drop${r.throttle_events > 1 ? "s" : ""}` : "";
        sessionLast.textContent = `Last: ${displayGameName(r.pkg)} Â· ${formatDuration(r.duration_s)} Â· ${avg} Â· ${jank} Â· peak ${r.max_temp_c || 0}Â°C${thermal}`;
      } else {
        sessionLast.textContent = "No session recorded yet.";
      }
    }
  }

  async function refreshSessionReport() {
    const raw = await sendSocketCmd("session_status");
    if (raw && typeof raw === "string") {
      try {
        const j = JSON.parse(raw);
        lastSessionReport = j.last || null;
        renderSession(j.session || {}, j.sleeping || []);
      } catch (e) {
        console.error("session_status parse:", e);
      }
    }
  }

  async function refreshSleepSettings() {
    const raw = await sendSocketCmd("get_sleep_settings");
    if (!raw || typeof raw !== "string") return;
    try {
      const j = JSON.parse(raw);
      sleepEnabled = j.enabled !== false;
      sleepCandidateCount = j.count || 0;
      if (sleepBadge) {
        sleepBadge.textContent = sleepEnabled ? "ON" : "OFF";
        sleepBadge.className = sleepEnabled ? "badge active" : "badge";
      }
      if (btnSleepToggle) {
        btnSleepToggle.textContent = sleepEnabled ? "ON" : "OFF";
        btnSleepToggle.classList.toggle("active", sleepEnabled);
      }
      if (sleepDesc) {
        const sleeping = (j.sleeping || []).length;
        sleepDesc.textContent = sleepEnabled
          ? `${j.count || 0} apps would sleep, ${sleeping} asleep now`
          : "Off. Nothing is slept when a session starts.";
      }
      if (sleepWhitelistInput && document.activeElement !== sleepWhitelistInput) {
        sleepWhitelistInput.value = (j.whitelist || []).join(", ");
      }
    } catch (e) {
      console.error("get_sleep_settings parse:", e);
    }
  }

  async function loadProbe() {
    const badge = document.getElementById("probe-badge");
    const raw = await sendSocketCmd("probe");
    if (!raw || typeof raw !== "string") return;
    try {
      const p = JSON.parse(raw).probe;
      if (!p) return;
      const set = (id, val) => {
        const el = document.getElementById(id);
        if (el) el.textContent = val;
      };
      set("probe-device", `${p.device || "--"} Â· ${p.model || "--"}`);
      set("probe-android", p.android ? `Android ${p.android}` : "--");
      set("probe-rom", p.rom || "--");
      set("probe-gos", p.gos ? "present" : "absent");
      set("probe-freeze", p.freeze || "--");
      set("probe-render", p.wm_size ? "wm size supported" : "not supported");
      set("probe-cpuset", p.cpuset ? p.cpuset_controllers || "present" : "absent");
      set("probe-root", p.root ? "root" : "no root");
      set("probe-selinux", p.selinux || "--");
      // Native Binder status: shows whether the dumpsys fallback is still in
      // use or the resident focused-task poller is live.
      try {
        const braw = await sendSocketCmd("binder_status");
        if (braw) {
          const bj = JSON.parse(braw);
          const el = document.getElementById("probe-binder");
          if (el) {
            el.textContent = bj.native ? "native (zero-fork)" : "dumpsys fallback";
          }
        }
      } catch (e) {}
      if (badge) {
        badge.textContent = "READY";
        badge.className = "badge active";
      }
    } catch (e) {
      console.error("probe parse:", e);
    }
  }

  // Module Harmony: read-only report of installed root modules and conflicts.
  let harmonyBusy = false;
  let harmonySeq = 0;

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function parseHarmonyPayload(raw) {
    if (!raw) return null;
    if (typeof raw === "object") return raw;
    if (typeof raw !== "string") return null;
    const text = raw.trim();
    if (!text) return null;
    try {
      const parsed = JSON.parse(text);
      if (!parsed || typeof parsed !== "object") return null;
      const hasReportFields =
        "modules" in parsed || "health" in parsed || "ownership" in parsed || "conflicts" in parsed;
      if (!hasReportFields && parsed.report && typeof parsed.report === "object") {
        return parsed.report;
      }
      if (!hasReportFields && parsed.data && typeof parsed.data === "object") {
        return parsed.data;
      }
      return parsed;
    } catch (e) {
      return null;
    }
  }

  function formatHarmonyAge(epochSeconds) {
    const ts = Number(epochSeconds);
    if (!isFinite(ts) || ts <= 0) return "";
    const diff = Math.max(0, Math.floor(Date.now() / 1000 - ts));
    if (diff < 60) return `${diff}s ago`;
    if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
    if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
    return `${Math.floor(diff / 86400)}d ago`;
  }

  function harmonyRssLabel(rssKb) {
    const kb = Number(rssKb);
    if (!isFinite(kb) || kb < 0) return "";
    if (kb >= 1024) return `${(kb / 1024).toFixed(1)} MB`;
    return `${Math.round(kb)} KB`;
  }

  function harmonyStateClass(state) {
    switch (String(state || "").toLowerCase()) {
      case "healthy":
        return "active";
      case "degraded":
        return "warn";
      case "error":
        return "danger";
      case "stopped":
        return "warn";
      default:
        return "";
    }
  }

  function harmonyPolicyClass(policy) {
    switch (String(policy || "").toLowerCase()) {
      case "own":
        return "active";
      case "shared":
        return "info";
      case "yield":
        return "warn";
      default:
        return "";
    }
  }

  function harmonySeverityClass(severity) {
    switch (String(severity || "").toLowerCase()) {
      case "error":
        return "danger";
      case "warning":
        return "warn";
      case "info":
        return "info";
      default:
        return "";
    }
  }

  function renderHarmony(report) {
    const summaryEl = document.getElementById("harmony-summary");
    const modulesEl = document.getElementById("harmony-modules");
    const ownershipEl = document.getElementById("harmony-ownership");
    const conflictsEl = document.getElementById("harmony-conflicts");
    if (!modulesEl || !ownershipEl || !conflictsEl) return;

    const modules = Array.isArray(report.modules) ? report.modules.filter((m) => m && typeof m === "object") : [];
    const healthList = Array.isArray(report.health) ? report.health.filter((h) => h && typeof h === "object") : [];
    const ownership = Array.isArray(report.ownership) ? report.ownership.filter((o) => o && typeof o === "object") : [];
    const conflicts = Array.isArray(report.conflicts) ? report.conflicts.filter((c) => c && typeof c === "object") : [];

    const healthById = {};
    healthList.forEach((h) => {
      if (h.id != null) healthById[String(h.id)] = h;
    });

    const policyByDomain = {};
    ownership.forEach((o) => {
      if (o.domain != null) policyByDomain[String(o.domain)] = o.secreto_policy || "unknown";
    });

    const rawSummary = report.health_summary && typeof report.health_summary === "object" ? report.health_summary : {};
    const countFor = (key) => {
      const n = Number(rawSummary[key]);
      if (isFinite(n)) return n;
      return healthList.filter((h) => String(h.state || "unknown").toLowerCase() === key).length;
    };
    const counts = {
      healthy: countFor("healthy"),
      degraded: countFor("degraded"),
      stopped: countFor("stopped"),
      error: countFor("error"),
    };

    if (summaryEl) {
      const mode = String(report.mode || "unknown").toUpperCase();
      const age = formatHarmonyAge(report.scanned_at);
      const parts = [
        `<span class="harmony-mode">${escapeHtml(mode)}</span>`,
        `<span class="harmony-count ok">${counts.healthy} healthy</span>`,
        `<span class="harmony-count warn">${counts.degraded} degraded</span>`,
        `<span class="harmony-count muted">${counts.stopped} stopped</span>`,
        `<span class="harmony-count bad">${counts.error} error</span>`,
      ];
      if (age) parts.push(`<span class="harmony-age">scanned ${escapeHtml(age)}</span>`);
      summaryEl.innerHTML = parts.join('<span class="harmony-sep">Â·</span>');
    }

    if (!modules.length) {
      modulesEl.innerHTML = '<div class="report-empty">No modules reported.</div>';
    } else {
      modulesEl.innerHTML = modules
        .map((m) => {
          const id = m.id != null ? String(m.id) : "";
          const name = m.name || id || "unknown";
          const h = healthById[id] || {};
          const state = String(h.state || "unknown").toLowerCase();
          const stateCls = harmonyStateClass(state);
          const knownBadge = m.known === true
            ? '<span class="badge active harmony-badge">known</span>'
            : '<span class="badge harmony-badge">unknown</span>';
          let enabledBadge;
          if (m.remove_pending === true) {
            enabledBadge = '<span class="badge danger harmony-badge">remove pending</span>';
          } else if (m.enabled === true) {
            enabledBadge = '<span class="badge active harmony-badge">enabled</span>';
          } else if (m.enabled === false) {
            enabledBadge = '<span class="badge warn harmony-badge">disabled</span>';
          } else {
            enabledBadge = '<span class="badge harmony-badge">state unknown</span>';
          }
          const stateBadge = `<span class="badge ${stateCls} harmony-badge">${escapeHtml(state)}</span>`;

          const metaParts = [];
          const pid = h.pid != null ? h.pid : (Array.isArray(m.pids) && m.pids.length ? m.pids[0] : null);
          if (pid != null) metaParts.push(`PID ${escapeHtml(pid)}`);
          const rssLabel = harmonyRssLabel(h.rss_kb != null ? h.rss_kb : m.rss_kb);
          if (rssLabel) metaParts.push(`RSS ${escapeHtml(rssLabel)}`);
          const cpu = Number(h.cpu_pct);
          if (h.cpu_pct != null && isFinite(cpu)) metaParts.push(`CPU ${escapeHtml(cpu.toFixed(1))}%`);
          const metaHtml = metaParts.length
            ? `<div class="harmony-meta">${metaParts.join('<span class="harmony-sep">Â·</span>')}</div>`
            : "";

          const domains = Array.isArray(m.domains)
            ? m.domains.filter((d) => d != null && d !== "")
            : [];
          const chipsHtml = domains.length
            ? `<div class="harmony-chips">${domains
                .map((d) => {
                  const domain = String(d);
                  const policy = policyByDomain[domain];
                  const policyHtml = policy
                    ? `<span class="harmony-chip-policy ${harmonyPolicyClass(policy)}">${escapeHtml(policy)}</span>`
                    : "";
                  return `<span class="harmony-chip">${escapeHtml(domain)}${policyHtml}</span>`;
                })
                .join("")}</div>`
            : "";

          const detail = typeof h.detail === "string" && h.detail.trim()
            ? `<div class="harmony-detail">${escapeHtml(h.detail)}</div>`
            : "";

          const version = m.version ? String(m.version) : "";
          const versionHtml = version
            ? `<div class="harmony-version">${escapeHtml(version)}</div>`
            : "";

          return `<div class="harmony-card">
            <div class="harmony-card-head">
              <div class="harmony-card-title">
                <strong class="harmony-name">${escapeHtml(name)}</strong>
                ${versionHtml}
              </div>
              <div class="harmony-badges">${knownBadge}${enabledBadge}${stateBadge}</div>
            </div>
            ${metaHtml}
            ${chipsHtml}
            ${detail}
          </div>`;
        })
        .join("");
    }

    if (!ownership.length) {
      ownershipEl.innerHTML = '<div class="report-empty">No ownership data reported.</div>';
    } else {
      ownershipEl.innerHTML = ownership
        .map((o) => {
          const domain = o.domain != null ? String(o.domain) : "--";
          const owner = o.owner != null && o.owner !== "" ? String(o.owner) : "unowned";
          const policy = String(o.secreto_policy || "unknown").toLowerCase();
          const reason = o.reason ? `<div class="harmony-reason">${escapeHtml(o.reason)}</div>` : "";
          return `<div class="harmony-row">
            <div class="harmony-row-head">
              <span class="harmony-domain">${escapeHtml(domain)}</span>
              <span class="harmony-owner">${escapeHtml(owner)}</span>
              <span class="harmony-chip-policy ${harmonyPolicyClass(policy)}">${escapeHtml(policy)}</span>
            </div>
            ${reason}
          </div>`;
        })
        .join("");
    }

    if (!conflicts.length) {
      conflictsEl.innerHTML = '<div class="report-empty">No conflicts detected.</div>';
    } else {
      conflictsEl.innerHTML = conflicts
        .map((c) => {
          const severity = String(c.severity || "info").toLowerCase();
          const sevCls = harmonySeverityClass(severity);
          const mods = Array.isArray(c.modules) ? c.modules.filter((x) => x != null).map(String) : [];
          const modsHtml = mods.length
            ? `<span class="harmony-conflict-mods">${escapeHtml(mods.join(" + "))}</span>`
            : "";
          const action = c.action ? `<span class="harmony-action">${escapeHtml(c.action)}</span>` : "";
          const message = c.message ? `<div class="harmony-message">${escapeHtml(c.message)}</div>` : "";
          return `<div class="harmony-row harmony-conflict">
            <div class="harmony-row-head">
              <span class="badge ${sevCls} harmony-badge">${escapeHtml(severity)}</span>
              ${modsHtml}
              ${action}
            </div>
            ${message}
          </div>`;
        })
        .join("");
    }
  }

  async function loadHarmony(force) {
    if (harmonyBusy && !force) return;
    harmonyBusy = true;
    const seq = ++harmonySeq;
    const summaryEl = document.getElementById("harmony-summary");
    const btn = document.getElementById("btn-harmony-scan");
    if (force) {
      if (btn) {
        btn.disabled = true;
        btn.textContent = "Scanning...";
      }
      if (summaryEl) summaryEl.textContent = "Status: scanning installed modules...";
      showToast("Scanning installed modules...");
    }
    let raw = null;
    try {
      raw = await sendSocketCmd(force ? "modules_scan" : "modules_get");
    } catch (e) {
      raw = null;
    }
    if (seq !== harmonySeq) return;
    const report = parseHarmonyPayload(raw);
    if (report) {
      renderHarmony(report);
      if (force) showToast("Module scan complete");
    } else if (summaryEl) {
      summaryEl.textContent = "Status: module report unavailable.";
      if (force) showToast("Module scan unavailable");
    }
    if (force && btn) {
      btn.disabled = false;
      btn.textContent = "Scan";
    }
    harmonyBusy = false;
  }

  document.getElementById("btn-harmony-scan")?.addEventListener("click", () => {
    loadHarmony(true);
  });

  // Module Harmony Phase 2: policy mode selector + plan preview / apply.
  const HARMONY_MODES = ["coexist", "secreto_first", "read_only"];
  let harmonyModeBusy = false;
  let harmonyModeSeq = 0;
  let harmonyPlanBusy = false;
  let harmonyPlanSeq = 0;
  let harmonyApplyBusy = false;
  let harmonyApplySeq = 0;

  // Generic, defensive JSON parser for mode / plan / apply replies. Unlike
  // parseHarmonyPayload this does not assume a module-report shape.
  function parseHarmonyJson(raw) {
    if (!raw) return null;
    if (typeof raw === "object") return Array.isArray(raw) ? null : raw;
    if (typeof raw !== "string") return null;
    const text = raw.trim();
    if (!text) return null;
    try {
      const parsed = JSON.parse(text);
      if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return null;
      return parsed;
    } catch (e) {
      return null;
    }
  }

  function setHarmonyApplyStatus(html) {
    const el = document.getElementById("harmony-apply-status");
    if (el) el.innerHTML = html;
  }

  async function loadHarmonyMode() {
    if (harmonyModeBusy) return;
    harmonyModeBusy = true;
    const seq = ++harmonyModeSeq;
    const select = document.getElementById("harmony-mode-select");
    let raw = null;
    try {
      raw = await sendSocketCmd("harmony_get_mode");
    } catch (e) {
      raw = null;
    }
    if (seq !== harmonyModeSeq) {
      harmonyModeBusy = false;
      return;
    }
    const data = parseHarmonyJson(raw);
    if (data && String(data.status).toLowerCase() === "ok" && HARMONY_MODES.indexOf(String(data.mode)) !== -1) {
      const mode = String(data.mode);
      if (select) {
        select.value = mode;
        select.dataset.harmonyMode = mode;
      }
      setHarmonyApplyStatus(`Mode: <span class="harmony-mode">${escapeHtml(mode.toUpperCase())}</span>`);
    } else {
      const message = data && data.message ? String(data.message) : "Mode unavailable.";
      setHarmonyApplyStatus(`Mode unavailable. ${escapeHtml(message)}`);
    }
    harmonyModeBusy = false;
  }

  const harmonyModeSelect = document.getElementById("harmony-mode-select");
  harmonyModeSelect?.addEventListener("change", async () => {
    const nextMode = harmonyModeSelect.value;
    if (HARMONY_MODES.indexOf(nextMode) === -1) return;
    if (harmonyModeSelect.dataset.harmonyMode && harmonyModeSelect.dataset.harmonyMode === nextMode) return;
    harmonyModeSelect.disabled = true;
    let raw = null;
    try {
      raw = await sendSocketCmd(`harmony_set_mode ${nextMode}`);
    } catch (e) {
      raw = null;
    }
    harmonyModeSelect.disabled = false;
    const data = parseHarmonyJson(raw);
    if (data && String(data.status).toLowerCase() === "ok" && HARMONY_MODES.indexOf(String(data.mode)) !== -1) {
      harmonyModeSelect.dataset.harmonyMode = String(data.mode);
      showToast(`Mode: ${data.mode}`);
      loadHarmonyMode();
      loadHarmony(false);
      previewHarmonyPlan();
    } else {
      const message = data && data.message ? String(data.message) : "Could not change mode.";
      if (harmonyModeSelect.dataset.harmonyMode) harmonyModeSelect.value = harmonyModeSelect.dataset.harmonyMode;
      showToast(`Failed: ${message}`);
      setHarmonyApplyStatus(`Mode change failed. ${escapeHtml(message)}`);
    }
  });

  function renderHarmonyPlanSummary(plan) {
    const actions = Array.isArray(plan.actions)
      ? plan.actions.filter((a) => a && typeof a === "object")
      : [];
    const applyActions = actions.filter((a) => String(a.action).toLowerCase() === "apply");
    const skipActions = actions.filter((a) => String(a.action).toLowerCase() !== "apply");
    const conflicts = Array.isArray(plan.conflicts) ? plan.conflicts.length : 0;
    const mode = String(plan.mode || "unknown");
    const parts = [
      `<div class="harmony-plan-head">Plan <span class="harmony-mode">${escapeHtml(mode.toUpperCase())}</span>: ` +
        `<span class="harmony-count ok">${applyActions.length} apply</span> Â· ` +
        `<span class="harmony-count warn">${skipActions.length} skip</span> Â· ` +
        `<span class="harmony-count ${conflicts ? "bad" : "muted"}">${conflicts} conflict${conflicts === 1 ? "" : "s"}</span></div>`,
    ];
    if (skipActions.length) {
      const cap = 8;
      const items = skipActions.slice(0, cap).map((a) => {
        const domain = a.domain != null ? String(a.domain) : "--";
        const action = String(a.action || "skip");
        const reason = a.reason ? ` â€” ${escapeHtml(a.reason)}` : "";
        return `<div class="harmony-plan-skip">` +
          `<span class="badge warn harmony-badge">${escapeHtml(action)}</span> ` +
          `<span class="harmony-domain">${escapeHtml(domain)}</span>${reason}</div>`;
      });
      if (skipActions.length > cap) {
        items.push(`<div class="harmony-plan-more">+${skipActions.length - cap} more</div>`);
      }
      parts.push(`<div class="harmony-plan-skips">${items.join("")}</div>`);
    }
    return parts.join("");
  }

  async function previewHarmonyPlan() {
    if (harmonyPlanBusy) return;
    harmonyPlanBusy = true;
    const seq = ++harmonyPlanSeq;
    const btn = document.getElementById("btn-harmony-preview");
    if (btn) {
      btn.disabled = true;
      btn.textContent = "Previewing...";
    }
    let raw = null;
    try {
      raw = await sendSocketCmd("harmony_plan");
    } catch (e) {
      raw = null;
    }
    if (seq !== harmonyPlanSeq) {
      harmonyPlanBusy = false;
      if (btn) btn.disabled = false;
      return;
    }
    const plan = parseHarmonyJson(raw);
    setHarmonyApplyStatus(plan ? renderHarmonyPlanSummary(plan) : "Plan unavailable.");
    if (btn) {
      btn.disabled = false;
      btn.textContent = "Preview plan";
    }
    harmonyPlanBusy = false;
  }

  async function applyHarmonyPlan() {
    if (harmonyApplyBusy) return;
    const confirmed = window.confirm(
      "Apply the current harmony plan?\n\n" +
        "This re-applies the current game profile under the selected policy: knobs you own are configured, " +
        "while knobs owned by other modules are left to their owners. Use Preview plan to inspect first."
    );
    if (!confirmed) return;
    harmonyApplyBusy = true;
    const seq = ++harmonyApplySeq;
    const btn = document.getElementById("btn-harmony-apply");
    if (btn) {
      btn.disabled = true;
      btn.textContent = "Applying...";
    }
    setHarmonyApplyStatus("Applying plan...");
    let raw = null;
    try {
      raw = await sendSocketCmd("harmony_apply");
    } catch (e) {
      raw = null;
    }
    if (seq !== harmonyApplySeq) {
      harmonyApplyBusy = false;
      if (btn) btn.disabled = false;
      return;
    }
    const res = parseHarmonyJson(raw);
    if (!res || String(res.status).toLowerCase() !== "ok") {
      const message = res && res.message ? String(res.message) : "Apply failed or unavailable.";
      setHarmonyApplyStatus(`Apply failed. ${escapeHtml(message)}`);
      showToast(`Apply failed: ${message}`);
    } else {
      const applied = Array.isArray(res.applied) ? res.applied.length : 0;
      const skipped = Array.isArray(res.skipped) ? res.skipped.length : 0;
      const drift = Array.isArray(res.drift) ? res.drift.length : 0;
      const mode = String(res.mode || "");
      setHarmonyApplyStatus(
        `<div class="harmony-plan-head">Applied <span class="harmony-count ok">${applied}</span> Â· ` +
          `skipped <span class="harmony-count warn">${skipped}</span> Â· ` +
          `drift <span class="harmony-count bad">${drift}</span>` +
          (mode ? ` Â· <span class="harmony-mode">${escapeHtml(mode.toUpperCase())}</span>` : "") +
          `</div>` +
          (res.message ? `<div class="harmony-plan-note">${escapeHtml(res.message)}</div>` : "")
      );
      showToast(`Harmony applied: ${applied} applied, ${skipped} skipped`);
    }
    if (btn) {
      btn.disabled = false;
      btn.textContent = "Apply plan";
    }
    harmonyApplyBusy = false;
    loadHarmony(false);
    previewHarmonyPlan();
  }

  document.getElementById("btn-harmony-preview")?.addEventListener("click", () => {
    previewHarmonyPlan();
  });
  document.getElementById("btn-harmony-apply")?.addEventListener("click", () => {
    applyHarmonyPlan();
  });

  // Module Harmony Phase 3: read-only sync status + recommendations.
  let harmonySyncBusy = false;
  let harmonySyncSeq = 0;
  let harmonyRecBusy = false;
  let harmonyRecSeq = 0;

  function harmonyAdapterStateClass(state) {
    switch (String(state || "").toLowerCase()) {
      case "active": return "active";
      case "ready": return "info";
      case "unsupported": return "warn";
      case "error": return "danger";
      default: return "";
    }
  }

  function harmonyActionLabel(action) {
    const s = String(action == null ? "" : action).trim();
    if (!s) return "";
    return s.charAt(0).toUpperCase() + s.slice(1);
  }

  async function loadHarmonySync() {
    if (harmonySyncBusy) return;
    harmonySyncBusy = true;
    const seq = ++harmonySyncSeq;
    const el = document.getElementById("harmony-sync-status");
    let raw = null;
    try {
      raw = await sendSocketCmd("harmony_sync_status");
    } catch (e) {
      raw = null;
    }
    if (seq !== harmonySyncSeq) {
      harmonySyncBusy = false;
      return;
    }
    if (!el) {
      harmonySyncBusy = false;
      return;
    }
    const data = parseHarmonyJson(raw);
    if (!data || String(data.status).toLowerCase() !== "ok" || !Array.isArray(data.adapters)) {
      el.innerHTML = '<div class="report-empty">Sync status unavailable.</div>';
      harmonySyncBusy = false;
      return;
    }
    const adapters = data.adapters.filter((a) => a && typeof a === "object");
    let body;
    if (!adapters.length) {
      body = '<div class="report-empty">No preset adapters reported.</div>';
    } else {
      body = adapters
        .map((a) => {
          const name = a.name != null ? String(a.name) : "unknown";
          const state = String(a.state || "unknown").toLowerCase();
          const stateBadge = `<span class="badge ${harmonyAdapterStateClass(state)} harmony-badge">${escapeHtml(state)}</span>`;
          const writableBadge = a.writable === true
            ? '<span class="badge active harmony-badge">writable</span>'
            : '<span class="badge harmony-badge">read-only</span>';
          const age = formatHarmonyAge(a.last_sync);
          const syncLabel = age ? `<span class="harmony-adapter-sync">synced ${escapeHtml(age)}</span>` : "";
          const detail = a.detail && String(a.detail).trim()
            ? `<div class="harmony-detail">${escapeHtml(a.detail)}</div>`
            : "";
          return `<div class="harmony-adapter">
            <div class="harmony-row-head">
              <span class="harmony-adapter-name">${escapeHtml(name)}</span>
              ${stateBadge}${writableBadge}${syncLabel}
            </div>
            ${detail}
          </div>`;
        })
        .join("");
    }
    let preset = "";
    if (data.global_preset != null && String(data.global_preset).trim()) {
      preset = `<div class="harmony-plan-note">Preset: ${escapeHtml(data.global_preset)}</div>`;
    }
    el.innerHTML = body + preset;
    harmonySyncBusy = false;
  }

  async function loadHarmonyRecommendations() {
    if (harmonyRecBusy) return;
    harmonyRecBusy = true;
    const seq = ++harmonyRecSeq;
    const el = document.getElementById("harmony-recommendations");
    let raw = null;
    try {
      raw = await sendSocketCmd("harmony_recommend");
    } catch (e) {
      raw = null;
    }
    if (seq !== harmonyRecSeq) {
      harmonyRecBusy = false;
      return;
    }
    if (!el) {
      harmonyRecBusy = false;
      return;
    }
    const data = parseHarmonyJson(raw);
    if (!data || String(data.status).toLowerCase() !== "ok" || !Array.isArray(data.recommendations)) {
      el.innerHTML = '<div class="report-empty">Recommendations unavailable.</div>';
      harmonyRecBusy = false;
      return;
    }
    const recs = data.recommendations.filter((r) => r && typeof r === "object");
    if (!recs.length) {
      el.innerHTML = '<div class="report-empty">No recommendations.</div>';
      harmonyRecBusy = false;
      return;
    }
    el.innerHTML = recs
      .map((r) => {
        const severity = String(r.severity || "info").toLowerCase();
        const sevCls = harmonySeverityClass(severity);
        const title = r.title != null && String(r.title).trim() ? String(r.title) : "Recommendation";
        const action = r.action && String(r.action).trim()
          ? `<span class="harmony-action">${escapeHtml(harmonyActionLabel(r.action))}</span>`
          : "";
        const mods = Array.isArray(r.modules) ? r.modules.filter((m) => m != null).map(String) : [];
        const modsHtml = mods.length
          ? `<span class="harmony-conflict-mods">${escapeHtml(mods.join(" + "))}</span>`
          : "";
        const detail = r.detail && String(r.detail).trim()
          ? `<div class="harmony-detail">${escapeHtml(r.detail)}</div>`
          : "";
        return `<div class="harmony-recommendation">
          <div class="harmony-row-head">
            <span class="badge ${sevCls} harmony-badge">${escapeHtml(severity)}</span>
            <strong class="harmony-rec-title">${escapeHtml(title)}</strong>
            ${action}
            ${modsHtml}
          </div>
          ${detail}
        </div>`;
      })
      .join("");
    harmonyRecBusy = false;
  }

  document.getElementById("btn-harmony-refresh-sync")?.addEventListener("click", () => {
    loadHarmonySync();
    loadHarmonyRecommendations();
    loadHarmony(false);
    loadHarmonyMode();
  });
  document.getElementById("btn-harmony-show-plan")?.addEventListener("click", () => {
    previewHarmonyPlan();
  });

  function reportWhen(epochSeconds) {
    const d = new Date((epochSeconds || 0) * 1000);
    if (isNaN(d.getTime())) return "--";
    const date = d.toLocaleDateString([], { month: "short", day: "numeric" });
    const time = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
    return `${date} ${time}`;
  }

  async function loadGameReports(pkg) {
    const listEl = document.getElementById("detail-reports");
    const adviceEl = document.getElementById("detail-advice");
    const countEl = document.getElementById("detail-report-count");
    if (!listEl) return;
    listEl.innerHTML = '<div class="report-empty">Loading reports...</div>';
    if (countEl) countEl.textContent = "";
    if (adviceEl) adviceEl.classList.add("hidden");
    const raw = await sendSocketCmd(`session_history ${pkg}`);
    if (!raw || typeof raw !== "string") {
      listEl.innerHTML = '<div class="report-empty">Reports unavailable.</div>';
      if (countEl) countEl.textContent = "UNAVAILABLE";
      return;
    }
    try {
      const j = JSON.parse(raw);
      const reports = j.reports || [];
      if (countEl) {
        countEl.textContent = reports.length
          ? `${reports.length} SESSION${reports.length === 1 ? "" : "S"}`
          : "NONE";
      }
      if (!reports.length) {
        listEl.innerHTML = '<div class="report-empty">No sessions recorded yet.</div>';
      } else {
        listEl.innerHTML = reports
          .map((r) => {
            const metrics = [
              formatDuration(r.duration_s),
              r.avg_fps != null ? `${r.avg_fps} avg` : "no fps",
              r.p1_low != null ? `${r.p1_low} 1%` : null,
              r.jank_pct != null ? `${r.jank_pct}% jank` : null,
              `${Math.round(r.max_temp_c || 0)}Â°C`,
              `${r.slept_apps || 0} asleep`,
              r.preset || "preset",
            ]
              .filter(Boolean)
              .join(" Â· ");
            const flag = r.throttle_events
              ? `${r.throttle_events} thermal`
              : r.reason === "idle"
                ? ""
                : r.reason || "";
            return `<div class="report-row"><span class="report-when">${escapeHtml(reportWhen(r.started_at))}</span><span class="report-flag">${escapeHtml(flag)}</span><span class="report-metrics">${escapeHtml(metrics)}</span></div>`;
          })
          .join("");
      }
      if (adviceEl && j.suggestion) {
        adviceEl.textContent = j.suggestion;
        adviceEl.classList.remove("hidden");
      }
    } catch (e) {
      listEl.innerHTML = '<div class="report-empty">Reports unavailable.</div>';
      if (countEl) countEl.textContent = "UNAVAILABLE";
    }
  }

  let reportsExpanded = false;

  function setReportsExpanded(open) {
    reportsExpanded = !!open;
    const head = document.getElementById("btn-toggle-reports");
    const body = document.getElementById("detail-reports-body");
    if (head) head.setAttribute("aria-expanded", reportsExpanded ? "true" : "false");
    if (body) body.classList.toggle("open", reportsExpanded);
  }

  let exportsExpanded = false;

  function setExportsExpanded(open) {
    exportsExpanded = !!open;
    const head = document.getElementById("btn-toggle-exports");
    const body = document.getElementById("detail-exports-body");
    if (head) head.setAttribute("aria-expanded", exportsExpanded ? "true" : "false");
    if (body) body.classList.toggle("open", exportsExpanded);
  }

  const exportModal = document.getElementById("export-modal");
  let exportChartData = null;

  function closeExportModal() {
    exportModal?.classList.add("hidden");
  }

  document.getElementById("btn-close-export-modal")?.addEventListener("click", closeExportModal);
  exportModal?.addEventListener("click", (e) => {
    if (e.target === exportModal) closeExportModal();
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && exportModal && !exportModal.classList.contains("hidden")) {
      closeExportModal();
    }
  });

  function exportSummaryHtml(series, stats) {
    const parts = [];
    parts.push(`<span>Durasi <b>${formatDuration(series.duration_s || 0)}</b></span>`);
    parts.push(`<span>Contoh data <b>${series.samples || 0}</b></span>`);
    if (stats.fpsMin != null) {
      parts.push(`<span>FPS min <b>${stats.fpsMin}</b></span>`);
      parts.push(`<span>rataÂ² <b>${stats.fpsAvg}</b></span>`);
      parts.push(`<span>maks <b>${stats.fpsMax}</b></span>`);
    }
    if (stats.tempMax != null) {
      parts.push(`<span>Suhu maks <b>${stats.tempMax}Â°C</b></span>`);
    }
    return parts.join("");
  }

  function drawExportChart(series) {
    const canvas = document.getElementById("export-chart");
    const emptyEl = document.getElementById("export-empty");
    if (!canvas) return;
    const points = Array.isArray(series.points) ? series.points : [];
    const fpsVals = points.map((p) => p.fps).filter((v) => typeof v === "number" && v > 0);
    const tempVals = points.map((p) => p.temp).filter((v) => typeof v === "number" && v > 0);
    if (points.length < 2) {
      emptyEl?.classList.remove("hidden");
      canvas.style.display = "none";
      return;
    }
    emptyEl?.classList.add("hidden");
    canvas.style.display = "block";

    const stats = {
      fpsMin: fpsVals.length ? Math.round(Math.min(...fpsVals)) : null,
      fpsMax: fpsVals.length ? Math.round(Math.max(...fpsVals)) : null,
      fpsAvg: fpsVals.length
        ? Math.round(fpsVals.reduce((a, b) => a + b, 0) / fpsVals.length)
        : null,
      tempMax: tempVals.length ? Math.round(Math.max(...tempVals) * 10) / 10 : null,
    };
    const summaryEl = document.getElementById("export-summary");
    if (summaryEl) summaryEl.innerHTML = exportSummaryHtml(series, stats);
    const legendEl = document.getElementById("export-legend");
    if (legendEl) {
      legendEl.innerHTML =
        '<span class="lg-item"><span class="lg-dot" style="background:var(--accent)"></span>FPS</span>' +
        '<span class="lg-item"><span class="lg-dot lg-warn"></span>Suhu CPU</span>' +
        '<span class="lg-item"><span class="lg-dot lg-crit"></span>Throttle WARN/CRIT</span>';
    }

    const dpr = window.devicePixelRatio || 1;
    const rect = canvas.getBoundingClientRect();
    const w = Math.max(240, Math.floor(rect.width));
    const h = Math.max(150, Math.floor(rect.height || 190));
    if (canvas.width !== Math.floor(w * dpr) || canvas.height !== Math.floor(h * dpr)) {
      canvas.width = Math.floor(w * dpr);
      canvas.height = Math.floor(h * dpr);
    }
    const ctx = canvas.getContext("2d");
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    const padL = 6;
    const padR = 6;
    const padT = 8;
    const padB = 16;
    const plotW = w - padL - padR;
    const plotH = h - padT - padB;
    const tMax = Math.max(1, series.duration_s || points[points.length - 1].t || 1);
    const fpsMax = Math.max(60, stats.fpsMax || 60);
    const xOf = (t) => padL + (Math.max(0, t) / tMax) * plotW;
    const yFps = (v) => padT + plotH - (Math.min(v, fpsMax) / fpsMax) * plotH;
    const yTemp = (v) => padT + plotH - ((Math.min(95, Math.max(50, v)) - 50) / 45) * plotH;

    // State bands behind the lines.
    points.forEach((p, i) => {
      const state = String(p.state || "").toUpperCase();
      if (state !== "WARN" && state !== "CRIT") return;
      const x0 = xOf(p.t);
      const next = points[i + 1];
      const x1 = next ? xOf(next.t) : padL + plotW;
      ctx.fillStyle = state === "CRIT" ? "rgba(242,108,108,0.16)" : "rgba(242,179,76,0.13)";
      ctx.fillRect(x0, padT, Math.max(1, x1 - x0), plotH);
    });

    // Baseline grid at 30/60 FPS.
    ctx.strokeStyle = "rgba(255,255,255,0.08)";
    ctx.lineWidth = 1;
    [30, 60].forEach((v) => {
      if (v > fpsMax) return;
      const y = yFps(v);
      ctx.beginPath();
      ctx.moveTo(padL, y);
      ctx.lineTo(padL + plotW, y);
      ctx.stroke();
    });

    const line = (getY, getV, color, width) => {
      ctx.beginPath();
      let started = false;
      points.forEach((p) => {
        const v = getV(p);
        if (typeof v !== "number" || v <= 0) {
          started = false;
          return;
        }
        const x = xOf(p.t);
        const y = getY(v);
        if (!started) {
          ctx.moveTo(x, y);
          started = true;
        } else {
          ctx.lineTo(x, y);
        }
      });
      ctx.strokeStyle = color;
      ctx.lineWidth = width;
      ctx.lineJoin = "round";
      ctx.stroke();
    };
    line(yTemp, (p) => p.temp, "#f2b34c", 1.4);
    line(yFps, (p) => p.fps, "#a8c7fa", 2);

    // Time axis labels.
    ctx.fillStyle = "rgba(230,225,233,0.55)";
    ctx.font = "10px system-ui, sans-serif";
    ctx.textBaseline = "bottom";
    ctx.textAlign = "left";
    ctx.fillText("0s", padL, h - 3);
    ctx.textAlign = "right";
    ctx.fillText(`${Math.round(tMax)}s`, padL + plotW, h - 3);
  }

  let exportChartSeq = 0;

  async function openExportChart(stem) {
    if (!stem) return;
    const seq = ++exportChartSeq;
    exportModal?.classList.remove("hidden");
    const titleEl = document.getElementById("export-modal-title");
    if (titleEl) titleEl.textContent = stem;
    const summaryEl = document.getElementById("export-summary");
    if (summaryEl) summaryEl.textContent = "Memuat grafik...";
    const emptyEl = document.getElementById("export-empty");
    emptyEl?.classList.add("hidden");
    const raw = await sendSocketCmd(`session_export_series ${stem}`);
    if (seq !== exportChartSeq) return; // sudah ada permintaan yang lebih baru
    const j = parseCmdResult(raw);
    if (!j || String(j.status || "").toLowerCase() !== "ok") {
      exportChartData = null;
      if (summaryEl) summaryEl.textContent = "";
      emptyEl?.classList.remove("hidden");
      const canvas = document.getElementById("export-chart");
      if (canvas) canvas.style.display = "none";
      showToast("Grafik gagal dimuat: " + cmdErrorMessage(raw));
      return;
    }
    exportChartData = j;
    drawExportChart(j);
  }

  window.__secretoOpenExport = openExportChart;

  async function loadGameExports(pkg) {
    const listEl = document.getElementById("detail-exports");
    const countEl = document.getElementById("detail-export-count");
    if (!listEl) return;
    listEl.innerHTML = '<div class="report-empty">Loading exports...</div>';
    if (countEl) countEl.textContent = "";
    const raw = await sendSocketCmd(`session_export_list ${pkg}`);
    if (!raw || typeof raw !== "string") {
      listEl.innerHTML = '<div class="report-empty">Exports unavailable.</div>';
      if (countEl) countEl.textContent = "UNAVAILABLE";
      return;
    }
    try {
      const j = JSON.parse(raw);
      const entries = j.exports || [];
      if (countEl) {
        countEl.textContent = entries.length
          ? `${entries.length} EXPORT${entries.length === 1 ? "" : "S"}`
          : "NONE";
      }
      if (!entries.length) {
        listEl.innerHTML = '<div class="report-empty">No exports yet. Record at least 30 seconds, then Export now.</div>';
      } else {
        listEl.innerHTML = entries
          .map((e) => {
            const sizeKb = e.size ? `${Math.round(e.size / 1024)}KB` : "";
            const when = reportWhen(e.mtime);
            const stemEsc = escapeHtml(e.stem || "");
            return `<div class="report-row"><span class="report-when">${escapeHtml(when)}</span><span class="report-flag">${escapeHtml(sizeKb)}</span><span class="report-metrics"><button class="btn btn-secondary btn-sm export-view-btn" data-stem="${stemEsc}">View</button> <button class="btn btn-secondary btn-sm export-dl-btn" data-stem="${stemEsc}">Copy</button></span></div>`;
          })
          .join("");
        // Wire up view/copy buttons.
        listEl.querySelectorAll(".export-view-btn").forEach((btn) => {
          btn.addEventListener("click", () => {
            openExportChart(btn.dataset.stem || "");
          });
        });
        listEl.querySelectorAll(".export-dl-btn").forEach((btn) => {
          btn.addEventListener("click", async () => {
            const stem = btn.dataset.stem;
            const data = await sendSocketCmd(`session_export ${stem}`);
            if (data) {
              try {
                await navigator.clipboard.writeText(data);
                btn.textContent = "Copied!";
                setTimeout(() => (btn.textContent = "Copy"), 1500);
              } catch (e) {
                // Clipboard may be unavailable in WebView; fall back to a
                // prompt so the user can manually copy.
                window.prompt("Copy this JSON:", data);
              }
            }
          });
        });
      }
    } catch (e) {
      listEl.innerHTML = '<div class="report-empty">Exports unavailable.</div>';
      if (countEl) countEl.textContent = "UNAVAILABLE";
    }
  }

  let renderStatus = null;
  let renderScaleSeq = 0;
  let renderScaleLoading = false;

  // Per-game auto-bypass, keyed by package like render scale so a slow reply
  // cannot paint the toggle of a game the user already left.
  let autoBypassMap = {};
  let autoBypassSeq = 0;
  let autoBypassLoading = false;
  let autoBypassPkg = "";

  function paintAutoBypass(pkg) {
    const desc = document.getElementById("bypass-desc");
    const btn = document.getElementById("btn-detail-autobypass");
    if (!desc || !btn) return;
    if (autoBypassLoading) {
      desc.textContent = "Memuat...";
      btn.disabled = true;
      return;
    }
    if (autoBypassPkg !== pkg || autoBypassMap[pkg] === undefined) {
      desc.textContent = "Status belum terbaca";
      btn.disabled = false;
      btn.textContent = "Toggle";
      btn.setAttribute("aria-checked", "false");
      return;
    }
    const on = !!autoBypassMap[pkg];
    desc.textContent = on
      ? "Aktif Â· charging dijeda saat game berjalan & tercolok"
      : "Nonaktif Â· charging normal saat game berjalan";
    btn.disabled = false;
    btn.textContent = on ? "Aktif" : "Nonaktif";
    btn.classList.toggle("btn-primary", on);
    btn.classList.toggle("btn-secondary", !on);
    btn.setAttribute("aria-checked", on ? "true" : "false");
  }

  async function loadAutoBypass(pkg) {
    const seq = ++autoBypassSeq;
    autoBypassPkg = pkg;
    autoBypassLoading = true;
    paintAutoBypass(pkg);
    const raw = await sendSocketCmd(`get_auto_bypass ${pkg}`);
    if (seq !== autoBypassSeq) return;
    autoBypassLoading = false;
    const j = parseCmdResult(raw);
    if (!j || String(j.status || "").toLowerCase() !== "ok"
        || String(j.pkg || "") !== pkg || autoBypassPkg !== pkg) {
      delete autoBypassMap[pkg];
      paintAutoBypass(pkg);
      showToast("Auto-bypass gagal dimuat: " + cmdErrorMessage(raw));
      return;
    }
    autoBypassMap[pkg] = !!j.auto_bypass;
    if (selectedGamePkg === pkg) paintAutoBypass(pkg);
  }

  document.getElementById("btn-detail-autobypass")?.addEventListener("click", async () => {
    const pkg = selectedGamePkg;
    if (!pkg || autoBypassLoading) return;
    const seq = ++autoBypassSeq;
    const next = !autoBypassMap[pkg];
    const btn = document.getElementById("btn-detail-autobypass");
    if (btn) btn.disabled = true;
    const raw = await sendSocketCmd(`set_auto_bypass ${pkg} ${next ? "1" : "0"}`);
    const j = parseCmdResult(raw);
    const ok = !!(j && String(j.status || "").toLowerCase() === "ok");
    if (btn) btn.disabled = false;
    // A newer game/detail load or toggle superseded this reply: discard it
    // and never paint or commit state for a package the user already left.
    if (seq !== autoBypassSeq || autoBypassPkg !== pkg || selectedGamePkg !== pkg) {
      if (selectedGamePkg === pkg) paintAutoBypass(pkg);
      return;
    }
    if (!ok) {
      paintAutoBypass(pkg);
      showToast("Auto-bypass gagal disimpan: " + cmdErrorMessage(raw));
      return;
    }
    if (String(j.pkg || pkg) !== pkg) return;
    autoBypassMap[pkg] = j.auto_bypass !== undefined ? !!j.auto_bypass : next;
    paintAutoBypass(pkg);
    showToast(
      autoBypassMap[pkg]
        ? "Auto-bypass aktif: charging dijeda saat main & tercolok."
        : "Auto-bypass nonaktif."
    );
  });

  function paintRenderScale(pkg) {
    const group = document.getElementById("detail-scale-group");
    const note = document.getElementById("detail-scale-note");
    if (!group) return;
    const supported = !!(renderStatus && renderStatus.supported);
    // Match the daemon: an explicit per-game entry wins, otherwise the game's
    // preset decides (BATTERY/BALANCED render at 720p, PERFORMANCE/ESPORTS stay
    // native). Showing "native" for an unset BALANCED game was misleading.
    const explicit = (renderStatus && renderStatus.scales || {})[pkg];
    const preset = String(((allGames || []).find((g) => g.pkg === pkg) || {}).preset || "BALANCED").toUpperCase();
    const presetDefault = preset === "BATTERY" || preset === "BALANCED" ? "720p" : "native";
    const mode = supported ? explicit || presetDefault : "native";
    group.querySelectorAll(".detail-scale").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.scale === mode);
      btn.disabled = renderScaleLoading || !supported;
    });
    if (note) {
      if (renderScaleLoading) {
        note.textContent = "Memuat status render scale...";
      } else if (!renderStatus) {
        note.textContent = "Status render scale belum bisa dibaca. Periksa koneksi daemon lalu buka ulang detail game.";
      } else if (!supported) {
        note.textContent = "This ROM does not expose wm size. Render scale is unavailable.";
      } else {
        const active = renderStatus.override_size
          ? `Active now: ${renderStatus.override_size}`
          : `Native panel: ${renderStatus.native}`;
        note.textContent = `${active}. 720p and 900p apply only while this game runs, and are reset on exit or reboot.`;
      }
    }
  }

  async function loadRenderScale(pkg) {
    const seq = ++renderScaleSeq;
    renderScaleLoading = true;
    paintRenderScale(pkg);
    const raw = await sendSocketCmd("get_render_scale");
    if (seq !== renderScaleSeq) return; // sudah ada permintaan yang lebih baru
    renderScaleLoading = false;
    const j = parseCmdResult(raw);
    if (!j || String(j.status || "").toLowerCase() !== "ok") {
      renderStatus = null;
      paintRenderScale(selectedGamePkg || pkg);
      showToast("Render scale gagal dimuat: " + cmdErrorMessage(raw));
      return;
    }
    renderStatus = j.render || null;
    paintRenderScale(selectedGamePkg || pkg);
  }

  function renderSnapshot(data) {
    if (!data) return;

    // Quick toggles follow the daemon truth on every poll, so reopening the
    // app always shows the real last state (no hardcoded defaults).
    bypassActive = !!(data.battery && data.battery.bypass_charging);
    dndActive = !!data.heads_up_blocked;
    renderBypassState();
    renderDndState();

    if (daemonStatus) {
      daemonStatus.textContent = "ONLINE";
      daemonStatus.className = "badge active";
    }

    // State
    const st = data.daemon_state || "IDLE";
    stateLabel.textContent = st;
    stateDot.className = "state-dot";
    if (st === "GAME") stateDot.classList.add("active");
    else if (st === "WARN") stateDot.classList.add("warn");
    else if (st === "CRIT") stateDot.classList.add("crit");

    // Hero Meta
    currentForegroundPkg = data.game_pkg || "";
    heroGame.textContent = displayGameName(currentForegroundPkg);
    const tempC = Math.round((data.temp_big_mc || 0) / 1000);
    heroTemp.textContent = `${tempC}Â°`;

    // Clocks
    const gpuMhz = Math.round((data.gpu?.current_clock || data.gpu?.min_clock || 0) / 1000);
    heroGpuClk.textContent = `${gpuMhz}M`;

    const cpuMhz = Math.round((data.cpu?.big?.cur_freq || data.cpu?.big?.min_freq || 0) / 1000);
    heroCpuClk.textContent = `${cpuMhz}M`;

    // Radial Ring Gauges calculation
    if (radialCpuFill) {
      const maxTemp = 92;
      const tempRatio = Math.min(1, Math.max(0, tempC / maxTemp));
      const cpuOffset = 264 * (1 - tempRatio);
      radialCpuFill.style.strokeDashoffset = cpuOffset;
      if (tempC >= 80) {
        radialCpuFill.style.stroke = "#ff4d5e";
      } else if (tempC >= 68) {
        radialCpuFill.style.stroke = "#ffb020";
      } else {
        radialCpuFill.style.stroke = "#00e676";
      }
    }

    const busy = Math.round(data.gpu?.busy_pct || 0);
    if (radialGpuFill) {
      const gpuMax = 1053;
      const gpuRatio = Math.min(1, Math.max(0, gpuMhz / gpuMax));
      const gpuOffset = 264 * (1 - gpuRatio);
      radialGpuFill.style.strokeDashoffset = gpuOffset;
    }
    if (heroGpuLoadSub) {
      heroGpuLoadSub.textContent = `${busy}% LOAD`;
    }

    // Active Preset Tag & Selector
    // Ada game di depan: preset game itu. Tidak ada: preset global terakhir.
    const activePreset = currentForegroundPkg
      ? (data.game_preset || "BALANCED").toUpperCase()
      : (globalPreset || "BALANCED");
    if (heroPresetTag) heroPresetTag.textContent = activePreset;
    paintPresetSegments(activePreset);
    const idleHint = document.getElementById("preset-idle-hint");
    if (idleHint) idleHint.classList.toggle("hidden", !!currentForegroundPkg);

    // Badges
    if (heroStutterGov) {
      if (data.is_game) {
        heroStutterGov.textContent = "Anti-Stutter";
        heroStutterGov.style.color = "#00e676";
      } else {
        heroStutterGov.textContent = "Stock";
        heroStutterGov.style.color = "";
      }
    }

    // Gauges
    gpuBusyFill.style.width = `${Math.min(100, Math.max(0, busy))}%`;
    gpuBusyText.textContent = `${busy}%`;
    gpuMinText.textContent = `Min: ${Math.round((data.gpu?.min_clock || 260000) / 1000)} MHz`;

    tempLittle.textContent = `${Math.round((data.temp_little_mc || 0) / 1000)}Â°`;
    tempGpu.textContent = `${Math.round((data.temp_gpu_mc || 0) / 1000)}Â°`;

    // Battery Telemetry
    if (data.battery) {
      const b = data.battery;
      const battCapEl = document.getElementById("batt-capacity");
      const battStatusEl = document.getElementById("batt-status-badge");
      const battCurrentEl = document.getElementById("batt-current");
      const battVoltageEl = document.getElementById("batt-voltage");
      const battTempEl = document.getElementById("batt-temp");
      const battPowerEl = document.getElementById("batt-power");

      if (battCapEl) battCapEl.textContent = `${b.capacity_pct || 0}%`;
      if (battStatusEl) {
        if (b.bypass_charging) {
          battStatusEl.textContent = "âš¡ Bypass Passthrough";
          battStatusEl.className = "battery-status-badge bypass";
        } else {
          battStatusEl.textContent = b.status || "Discharging";
          battStatusEl.className = "battery-status-badge";
          if (b.status === "Charging") battStatusEl.classList.add("charging");
        }
      }
      if (btnQuickBypass && lblQuickBypass) {
        if (b.bypass_charging) {
          btnQuickBypass.classList.add("active");
          lblQuickBypass.textContent = "PASSTHROUGH";
        } else {
          btnQuickBypass.classList.remove("active");
          lblQuickBypass.textContent = "BYPASS CHG";
        }
      }
      if (battCurrentEl) {
        const sign = b.current_now_ma > 0 ? "+" : "";
        battCurrentEl.textContent = `${sign}${b.current_now_ma || 0} mA`;
      }
      if (battVoltageEl) {
        const volts = ((b.voltage_now_mv || 0) / 1000).toFixed(2);
        battVoltageEl.textContent = `${volts} V`;
      }
      if (battTempEl) battTempEl.textContent = `${(b.temp_c || 0).toFixed(1)}Â°C`;
      if (battPowerEl) battPowerEl.textContent = `${(b.power_w || 0).toFixed(2)} W`;
    }

    // GOS Status
    const heroGosVal = document.getElementById("hero-gos-val");
    const heroGosChip = document.getElementById("hero-gos-chip");
    const btnQuickGosWeb = document.getElementById("btn-quick-gos-web");
    const lblQuickGosWeb = document.getElementById("lbl-quick-gos-web");
    const gosBadge = document.getElementById("gos-badge");
    const gosStatus = document.getElementById("gos-status");

    const isGosDefeated = !!data.gos_disabled;
    const hasGosPkg = data.has_gos !== false;

    const gosPanel = document.getElementById("gos-title")?.closest(".panel");
    if (gosPanel) gosPanel.style.display = hasGosPkg ? "" : "none";

    if (heroGosVal) {
      if (!hasGosPkg) {
        heroGosVal.textContent = "AOSP";
        heroGosVal.style.color = "#00e676";
      } else {
        heroGosVal.textContent = isGosDefeated ? "BYPASS" : "ACTIVE";
        heroGosVal.style.color = isGosDefeated ? "#00e676" : "#ffb020";
      }
    }
    if (heroGosChip) {
      heroGosChip.style.color = (isGosDefeated || !hasGosPkg) ? "#00e676" : "#ffb020";
    }
    if (btnQuickGosWeb && lblQuickGosWeb) {
      if (!hasGosPkg) {
        btnQuickGosWeb.classList.remove("active");
        btnQuickGosWeb.disabled = true;
        btnQuickGosWeb.style.opacity = "0.6";
        lblQuickGosWeb.textContent = "NO GOS (AOSP)";
      } else {
        btnQuickGosWeb.disabled = false;
        btnQuickGosWeb.style.opacity = "1";
        btnQuickGosWeb.classList.toggle("active", isGosDefeated);
        lblQuickGosWeb.textContent = isGosDefeated ? "GOS KILLED" : "GOS BYPASS";
      }
    }
    if (gosBadge) {
      if (!hasGosPkg) {
        gosBadge.textContent = "NOT PRESENT (AOSP)";
        gosBadge.className = "badge active";
      } else {
        gosBadge.textContent = isGosDefeated ? "BYPASS ACTIVE" : "ENFORCED";
        gosBadge.className = isGosDefeated ? "badge active" : "badge warn";
      }
    }
    if (gosStatus) {
      if (!hasGosPkg) {
        gosStatus.textContent = "Status: Samsung GOS is not installed on this ROM (AOSP/GSI). No built-in GOS throttling.";
      } else {
        gosStatus.textContent = isGosDefeated
          ? "Status: GOS disabled (no downclocking, no throttling)"
          : "Status: GOS active (GameSDK caps GPU clock and FPS)";
      }
    }

    // Daemon Meta
    if (daemonUptime) daemonUptime.textContent = `${data.daemon_uptime_s || 0}s`;
    if (snapshotStatus) snapshotStatus.textContent = data.stock_saved ? "SAVED" : "NONE";

    renderSession(data.session || {}, data.sleeping_apps || []);

    // Net Meta
    if (data.net) {
      if (data.net.interface && netIface) netIface.textContent = data.net.interface;
      if (data.net.congestion_control && netCcBadge) netCcBadge.textContent = data.net.congestion_control;
    }

    // Highlight active game card if tab-games is open
    updateActiveGameCard();

    // Render live frametime graph
    renderFrametimeGraph(data.fps || 0);
  }

  function updateActiveGameCard() {
    if (!gamesContainer || lastActiveCardPkg === currentForegroundPkg) return;
    lastActiveCardPkg = currentForegroundPkg;
    const cards = gamesContainer.querySelectorAll(".game-item");
    cards.forEach((card) => {
      const pkg = card.dataset.pkg;
      if (currentForegroundPkg && pkg === currentForegroundPkg) {
        card.classList.add("active-profile");
      } else {
        card.classList.remove("active-profile");
      }
    });
  }

  // Telemetry Poller
  let telemetryVisible = true;
  document.addEventListener("visibilitychange", () => {
    telemetryVisible = document.visibilityState === "visible";
  });

  let daemonOnline = null;
  // Preset global terakhir (BATTERY|BALANCED|PERFORMANCE|ESPORTS), null = belum ada override.
  let globalPreset = null;
  const PRESET_MODE = { BATTERY: "powersave", BALANCED: "balance", PERFORMANCE: "performance", ESPORTS: "fast" };
  const PRESET_FROM_FILE = { ECO: "BATTERY", BALANCED: "BALANCED", PERFORMANCE: "PERFORMANCE", ESPORTS: "ESPORTS" };
  // Kebenaran tiap preset: hanya teks yang memang dijalankan oleh policy.
  const PRESET_DESC = {
    BATTERY: "30 FPS hemat daya Â· GPU 260â€“385 MHz Â· render 720p",
    BALANCED: "60 FPS seimbang Â· GPU 455â€“764 MHz Â· render 720p",
    PERFORMANCE: "CPU maksimal Â· turun otomatis saat 82Â°C",
    ESPORTS: "60 FPS terkunci Â· smart ceiling 7 level Â· tanpa turun kecuali darurat"
  };
  const PRESET_FPS = { BATTERY: "30", BALANCED: "60", PERFORMANCE: "60+", ESPORTS: "60" };
  const SMART_CEILING_TEXT = "Smart ceiling aktif Â· 79â€“82Â°C";

  function setDaemonActions(enabled) {
    [
      "btn-emergency-restore",
      "btn-gos-disable",
      "btn-gos-restore",
      "btn-scan-games",
      "btn-quick-bypass",
      "btn-quick-dnd",
      "btn-quick-gos-web",
      "btn-quick-ping",
      "btn-session-end",
      "btn-session-wake",
      "btn-sleep-toggle",
      "btn-sleep-save",
    ].forEach((id) => {
      const el = document.getElementById(id);
      if (!el) return;
      el.disabled = !enabled;
      if (enabled) el.removeAttribute("title");
      else el.title = "Daemon offline";
    });
  }

  function setEngineBadge(online) {
    const cluster = document.querySelector(".cluster-state");
    const label = document.querySelector(".engine-badge-text");
    if (cluster) cluster.classList.toggle("is-offline", !online);
    if (label) label.textContent = online ? "ENGINE ARMED" : "ENGINE OFFLINE";
  }

  // Baca setelan terakhir dari daemon/disk saat app dibuka, supaya UI tidak
  // kembali ke default setiap kali dibuka ulang.
  async function syncPersistedState() {
    try {
      const b = JSON.parse((await sendSocketCmd("get_bypass_charge")) || "{}");
      if (typeof b.bypass === "boolean") {
        bypassActive = b.bypass;
        renderBypassState();
      }
    } catch (e) {}
    try {
      const h = JSON.parse((await sendSocketCmd("get_heads_up")) || "{}");
      if (typeof h.enabled === "boolean") {
        dndActive = !h.enabled;
        renderDndState();
      }
    } catch (e) {}
    const raw = await execCmd("cat /data/adb/secreto_space/global_preset 2>/dev/null");
    const name = typeof raw === "string" ? raw.trim().toUpperCase() : "";
    globalPreset = name ? (PRESET_FROM_FILE[name] || null) : null;
  }

  function updatePresetMeta(active) {
    const key = (active || "BALANCED").toUpperCase();
    if (presetDescEl) presetDescEl.textContent = PRESET_DESC[key] || PRESET_DESC.BALANCED;
    if (presetFpsBadge) presetFpsBadge.textContent = "FPS target " + (PRESET_FPS[key] || PRESET_FPS.BALANCED);
    if (presetSmartCeiling) {
      presetSmartCeiling.textContent = SMART_CEILING_TEXT;
      presetSmartCeiling.classList.toggle("hidden", key !== "ESPORTS");
    }
  }

  function paintPresetSegments(active) {
    if (!presetSegmentBtns || !presetSegmentBtns.length) return;
    presetSegmentBtns.forEach((btn) => {
      const p = (btn.getAttribute("data-preset") || "").toUpperCase();
      btn.classList.toggle("active", p === active);
      btn.disabled = false;
    });
    updatePresetMeta(active);
  }

  function setDaemonOffline() {
    if (stateLabel) stateLabel.textContent = "OFFLINE";
    if (stateDot) stateDot.className = "state-dot crit";
    if (heroGame) heroGame.textContent = "Daemon offline";
    if (heroTemp) heroTemp.textContent = "--Â°";
    if (heroGpuClk) heroGpuClk.textContent = "--M";
    if (heroCpuClk) heroCpuClk.textContent = "--M";
    if (daemonStatus) daemonStatus.textContent = "OFFLINE";
    if (daemonStatus) daemonStatus.className = "badge danger";
    if (daemonOnline !== false) {
      daemonOnline = false;
      setDaemonActions(false);
      setEngineBadge(false);
      const statusLine = document.getElementById("gos-status");
      if (statusLine) statusLine.textContent = "Status: waiting for the daemon";
      const badge = document.getElementById("gos-badge");
      if (badge) {
        badge.textContent = "UNKNOWN";
        badge.className = "badge";
      }
      const gosVal = document.getElementById("hero-gos-val");
      if (gosVal) {
        gosVal.textContent = "--";
        gosVal.style.color = "";
      }
    }
  }

  async function pollTelemetry() {
    if (!telemetryVisible) return;
    if (previewMode) {
      const state = ["IDLE", "GAME", "WARN", "CRIT"].includes(previewState) ? previewState : "GAME";
      const mock = {
        daemon_state: state,
        game_pkg: state === "IDLE" ? "" : "com.tencent.ig",
        is_game: state !== "IDLE",
        temp_big_mc: state === "CRIT" ? 91000 : state === "WARN" ? 86000 : 48000,
        temp_little_mc: 41000,
        temp_gpu_mc: 42000,
        fps: state === "IDLE" ? 0 : 58.4,
        p1_low_fps: state === "IDLE" ? 0 : 49.2,
        gpu: {
          governor: state === "IDLE" ? "Interactive" : "Booster",
          min_clock: state === "IDLE" ? 260000 : 455000,
          current_clock: state === "IDLE" ? 385000 : 572000,
          busy_pct: state === "IDLE" ? 18.0 : 64.0,
        },
        cpu: {
          little: { gov: "energy_adaptive", min_freq: 702000, cur_freq: 1222000 },
          big: { gov: state === "IDLE" ? "energy_adaptive" : "performance", min_freq: 1040000, cur_freq: 1508000 },
        },
        net: {
          interface: "wlan0",
          congestion_control: "bbr",
        },
        battery: {
          status: "Discharging",
          capacity_pct: 74,
          current_now_ma: -420,
          voltage_now_mv: 3820,
          temp_c: 31.2,
          power_w: 1.61,
        },
        daemon_uptime_s: 128,
        stock_saved: true,
      };
      const banner = document.getElementById("preview-banner");
      if (banner) banner.classList.remove("hidden");
      renderSnapshot(mock);
      const previewBadge = document.getElementById("net-health-badge");
      if (previewBadge) {
        previewBadge.textContent = "PREVIEW";
        previewBadge.className = "badge active";
      }
      return;
    }
    let raw = await sendSocketCmd("snapshot");
    if (!raw) {
      raw = await execCmd("cat /data/local/tmp/secreto-snapshot.json 2>/dev/null");
    }
    if (raw && typeof raw === "string") {
      try {
        const snap = JSON.parse(raw);
        if (daemonOnline !== true) {
          daemonOnline = true;
          setDaemonActions(true);
          setEngineBadge(true);
          refreshGosStatus();
          syncPersistedState();
        }
        renderSnapshot(snap);
        if (daemonStatus) {
          daemonStatus.textContent = "ONLINE";
          daemonStatus.className = "badge active";
        }
        return;
      } catch (e) {
        // partial read ignored
      }
    }
    setDaemonOffline();
  }

  setInterval(pollTelemetry, 1000);
  pollTelemetry();

  // ==========================================
  // GAME LIBRARY CONTROLLER (Auto + Manual)
  // ==========================================

  // Golden-angle hue spread: adjacent games never collide on the color wheel.
  function charSumHue(str) {
    const hash = String(str || "?").split("").reduce((a, c) => a + c.charCodeAt(0), 0);
    return Math.round((hash * 137.508) % 360);
  }

  // ---- Game art (real icon / banner pulled by the native bridge) ----
  // Store artwork is fetched once per package and cached in memory, so
  // re-rendering the grid or swiping the carousel never re-decodes it.
  const gameArtCache = Object.create(null);
  const gameArtQueued = Object.create(null);
  const gameArtFailedAt = Object.create(null);

  function hexToHue(hex) {
    if (!hex || hex.charAt(0) !== "#" || hex.length < 7) return null;
    const r = parseInt(hex.slice(1, 3), 16) / 255;
    const g = parseInt(hex.slice(3, 5), 16) / 255;
    const b = parseInt(hex.slice(5, 7), 16) / 255;
    if ([r, g, b].some((v) => Number.isNaN(v))) return null;
    const max = Math.max(r, g, b);
    const min = Math.min(r, g, b);
    if (max === min) return 210;
    const d = max - min;
    let h;
    if (max === r) h = ((g - b) / d) % 6;
    else if (max === g) h = (b - r) / d + 2;
    else h = (r - g) / d + 4;
    h *= 60;
    return Math.round((h + 360) % 360);
  }

  function requestGameArt(pkg) {
    if (!pkg || gameArtCache[pkg] || gameArtQueued[pkg]) return;
    const failedAt = gameArtFailedAt[pkg];
    if (failedAt && Date.now() - failedAt < 10 * 60 * 1000) return;
    if (!window._nativeBridge || typeof window._nativeBridge.getGameArt !== "function") return;
    gameArtQueued[pkg] = true;
    try {
      window._nativeBridge.getGameArt(pkg, "__secretoApplyGameArt");
    } catch (err) {
      gameArtQueued[pkg] = false;
    }
  }

  // Only allow safe same-origin/data art URLs; never inject arbitrary schemes.
  function safeArtUrl(value) {
    if (typeof value !== "string" || !value.trim()) return "";
    const raw = value.trim();
    if (/^(?:https?:)?\/\//i.test(raw) || /^data:image\/(?:png|jpe?g|webp|gif);base64,[a-z0-9+/=]+$/i.test(raw)) {
      return raw;
    }
    return "";
  }

  window.__secretoApplyGameArt = function (raw) {
    let art = null;
    try {
      art = typeof raw === "string" ? JSON.parse(raw) : raw;
    } catch (err) {
      return;
    }
    if (!art || !art.pkg) return;
    gameArtQueued[art.pkg] = false;
    art.cover = safeArtUrl(art.cover);
    art.icon = safeArtUrl(art.icon);
    if (!art.cover && !art.icon) {
      gameArtFailedAt[art.pkg] = Date.now();
      return;
    }
    gameArtCache[art.pkg] = art;
    paintGameArt(art.pkg);
  };

  function clearGameArt(card) {
    card.classList.remove("card-has-art", "card-has-icon");
    const layer = card.querySelector(".card-art");
    if (layer) layer.remove();
    const icon = card.querySelector(".game-tile-icon");
    if (icon) icon.remove();
  }

  function paintGameArt(pkg) {
    const art = gameArtCache[pkg];
    if (!art) return;
    const hue = hexToHue(art.color);

    const selector = `.game-item[data-pkg="${CSS.escape(pkg)}"], .cover-card[data-pkg="${CSS.escape(pkg)}"]`;
    document
      .querySelectorAll(selector)
      .forEach((card) => {
        if (hue !== null) card.style.setProperty("--tile-hue", hue);

        if (art.cover) {
          let layer = card.querySelector(".card-art");
          if (!layer) {
            layer = document.createElement("div");
            layer.className = "card-art";
            layer.setAttribute("aria-hidden", "true");
            card.insertBefore(layer, card.firstChild);
          }
          if (layer.dataset.artPkg !== pkg) {
            layer.style.backgroundImage = `url("${art.cover}")`;
            layer.dataset.artPkg = pkg;
          }
          card.classList.add("card-has-art");
          requestAnimationFrame(() => layer.classList.add("is-loaded"));
        }

        if (art.icon) {
          let holder = card.querySelector(".game-tile-icon");
          if (!holder) {
            holder = document.createElement("div");
            holder.className = "game-tile-icon";
            holder.setAttribute("aria-hidden", "true");
            const anchor = card.querySelector(".game-tile-initial");
            if (anchor) card.insertBefore(holder, anchor.nextSibling);
            else card.appendChild(holder);
          }
          if (holder.dataset.artPkg !== pkg) {
            const img = document.createElement("img");
            img.alt = "";
            img.src = art.icon;
            holder.replaceChildren(img);
            holder.dataset.artPkg = pkg;
          }
          card.classList.add("card-has-icon");
          requestAnimationFrame(() => holder.classList.add("is-loaded"));
        }
      });

    const detailIcon = document.getElementById("detail-game-icon");
    if (detailIcon && selectedGamePkg === pkg && art.icon) {
      const img = document.createElement("img");
      img.alt = "";
      img.src = art.icon;
      detailIcon.replaceChildren(img);
      detailIcon.classList.add("has-art");
    }
  }

  function hydrateGameArt(card, pkg) {
    if (gameArtCache[pkg]) {
      paintGameArt(pkg);
      return;
    }
    clearGameArt(card);
    requestGameArt(pkg);
  }

  function buildGameCardData(game) {
    const sourceClass =
      game.source === "manual"
        ? "chip-source-manual"
        : game.source === "config"
        ? "chip-source-config"
        : game.source === "auto"
        ? "chip-source-auto"
        : "chip-source-builtin";

    const sourceLabel =
      game.source === "manual"
        ? "MANUAL"
        : game.source === "config"
        ? "CONFIG"
        : game.source === "auto"
        ? "AUTO"
        : "BUILTIN";

    const currentPreset = (game.preset || "BALANCED").toUpperCase();
    const rawProfile = game.profile || "";
    const presetPrefix = `${currentPreset} \u2022 `;
    const profileText = rawProfile.toUpperCase().startsWith(presetPrefix)
      ? rawProfile.slice(presetPrefix.length)
      : rawProfile;

    const initial = (game.name || "?").trim().charAt(0).toUpperCase();
    const hue = charSumHue(game.pkg);

    return { sourceClass, sourceLabel, currentPreset, profileText, initial, hue };
  }

  function gameCardInnerHTML(game, d) {
    const nameEsc = escapeHtml(game.name || "");
    const pkgEsc = escapeHtml(game.pkg || "");
    const presetEsc = escapeHtml(d.currentPreset || "BALANCED");
    const presetClass = escapeHtml(String(d.currentPreset || "BALANCED").toLowerCase());
    return `
      <div class="game-tile-top">
        <span class="game-tile-source ${escapeHtml(d.sourceClass)}">${escapeHtml(d.sourceLabel)}</span>
        <span class="game-tile-preset preset-badge preset-badge-${presetClass}">${presetEsc}</span>
      </div>
      <div class="game-tile-initial">${escapeHtml(d.initial)}</div>
      <div class="game-tile-bottom">
        <div class="game-tile-title">${nameEsc}</div>
        <div class="game-tile-sub">${pkgEsc}</div>
        <button class="game-play-btn inline-launch" data-pkg="${pkgEsc}" aria-label="Play ${nameEsc}" title="Play ${nameEsc}">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 5v14l11-7z"/></svg>
          <span>Play</span>
        </button>
      </div>
    `;
  }

  function bindGameCardEvents(scope) {
    scope.querySelectorAll(".game-item").forEach((item) => {
      item.addEventListener("click", (e) => {
        if (e.target.closest("button,input,select")) return;
        openGameDetail(item.dataset.pkg);
      });
    });
    scope.querySelectorAll(".inline-launch").forEach((btn) => {
      btn.addEventListener("click", (e) => {
        e.stopPropagation();
        if (window._nativeBridge && typeof window._nativeBridge.launchGame === "function") {
          window._nativeBridge.launchGame(btn.dataset.pkg);
        } else {
          showToast("Could not launch game. Make sure it is installed.");
        }
      });
    });
  }

  function renderGamesList(games) {
    if (!gamesContainer) return;

    // Empty state handling (shared by both modes)
    if (!games || games.length === 0) {
      if (gamesViewMode === "carousel" && gamesCarouselView) {
        gamesCarouselView.classList.add("hidden");
      }
      gamesContainer.classList.remove("hidden");
      gamesContainer.className = "games-grid";
      gamesContainer.innerHTML = `
        <div class="empty-state">
          <span class="empty-state-glyph" aria-hidden="true">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
              <path d="M6.5 8.5h11a3.5 3.5 0 0 1 3.4 4.3l-.8 3.4a2.4 2.4 0 0 1-4.2 1L14.4 15H9.6l-1.5 2.2a2.4 2.4 0 0 1-4.2-1l-.8-3.4A3.5 3.5 0 0 1 6.5 8.5z"/>
              <path d="M8 11.4v2M7 12.4h2M15.6 12h.01M17.4 13.4h.01"/>
            </svg>
          </span>
          <p class="empty-state-title">No games matched</p>
          <p class="empty-state-desc">Only installed game apps are listed here.</p>
        </div>`;
      return;
    }

    // Always build the grid DOM so data stays fresh when toggling modes
    gamesContainer.innerHTML = "";
    gamesContainer.className = "games-grid";
    games.forEach((game) => {
      const item = document.createElement("div");
      item.className = "game-item";
      item.dataset.pkg = game.pkg;
      if (currentForegroundPkg && game.pkg === currentForegroundPkg) {
        item.classList.add("active-profile");
      }
      const d = buildGameCardData(game);
      item.style.setProperty("--tile-hue", d.hue);
      item.innerHTML = gameCardInnerHTML(game, d);
      gamesContainer.appendChild(item);
      hydrateGameArt(item, game.pkg);
    });
    bindGameCardEvents(gamesContainer);

    // Also (re)render the carousel data model for instant toggle
    carouselFiltered = games;
    if (carouselIndex >= games.length) carouselIndex = 0;
    if (gamesViewMode === "carousel") {
      // Hide grid, show carousel, render it
      gamesContainer.classList.add("hidden");
      if (gamesCarouselView) gamesCarouselView.classList.remove("hidden");
      renderCarousel(games);
    } else {
      // Grid mode: ensure carousel is hidden
      if (gamesCarouselView) gamesCarouselView.classList.add("hidden");
      gamesContainer.classList.remove("hidden");
    }
  }

  // Touch swipe state for carousel
  let swipeStartX = 0;
  let swipeStartY = 0;
  let swipeDeltaX = 0;
  let isSwiping = false;
  let swipeMoved = false;
  let swipeLastX = 0;
  let swipeLastT = 0;
  let swipeVelocity = 0;
  let dragFrame = 0;
  let pendingDragPx = 0;

  function bindCarouselSwipe() {
    if (!carouselStage) return;

    carouselStage.addEventListener("touchstart", (e) => {
      if (e.touches.length !== 1) return;
      swipeStartX = e.touches[0].clientX;
      swipeStartY = e.touches[0].clientY;
      swipeLastX = swipeStartX;
      swipeLastT = Date.now();
      swipeDeltaX = 0;
      swipeVelocity = 0;
      isSwiping = false;
      swipeMoved = false;
    }, { passive: true });

    carouselStage.addEventListener("touchmove", (e) => {
      if (e.touches.length !== 1) return;
      const cx = e.touches[0].clientX;
      const dx = cx - swipeStartX;
      const dy = e.touches[0].clientY - swipeStartY;
      // Determine direction on first significant move
      if (!swipeMoved && (Math.abs(dx) > 8 || Math.abs(dy) > 8)) {
        isSwiping = Math.abs(dx) > Math.abs(dy);
        swipeMoved = true;
      }
      if (isSwiping) {
        swipeDeltaX = dx;
        // Track velocity for flick detection
        const now = Date.now();
        const dt = now - swipeLastT;
        if (dt > 0) {
          swipeVelocity = (cx - swipeLastX) / dt; // px/ms
        }
        swipeLastX = cx;
        swipeLastT = now;
        e.preventDefault();
        // Live drag: update card positions in real-time
        applyDragOffset(carouselFiltered, dx);
      }
    }, { passive: false });

    carouselStage.addEventListener("touchend", () => {
      if (!swipeMoved) return;
      const threshold = 40;
      // Velocity-based flick: fast swipe (>0.6 px/ms) nudges 1 extra slide
      const fastFlick = Math.abs(swipeVelocity) > 0.6;
      // Re-enable transition for spring snap-back
      carouselStage.querySelectorAll(".cover-card").forEach((c) => {
        c.style.transition = "";
      });
      if (swipeDeltaX < -threshold) {
        // Swipe left -> next
        if (carouselFiltered.length > 0) {
          let step = fastFlick ? 2 : 1;
          carouselIndex = Math.min(carouselIndex + step, carouselFiltered.length - 1);
          layoutCarousel(0, false);
          updateHeroAndDots(carouselFiltered);
        }
      } else if (swipeDeltaX > threshold) {
        // Swipe right -> prev
        if (carouselFiltered.length > 0) {
          let step = fastFlick ? 2 : 1;
          carouselIndex = Math.max(carouselIndex - step, 0);
          layoutCarousel(0, false);
          updateHeroAndDots(carouselFiltered);
        }
      } else {
        // Not enough drag: snap back to current
        layoutCarousel(0, false);
      }
      isSwiping = false;
      swipeMoved = false;
      swipeDeltaX = 0;
      swipeVelocity = 0;
    }, { passive: true });

    // Also support mouse drag for desktop preview
    let mouseDown = false;
    let mouseStartX = 0;
    carouselStage.addEventListener("mousedown", (e) => {
      if (e.target.closest("button,input,select")) return;
      mouseDown = true;
      mouseStartX = e.clientX;
    });
    carouselStage.addEventListener("mousemove", (e) => {
      if (!mouseDown) return;
      const dx = e.clientX - mouseStartX;
      applyDragOffset(carouselFiltered, dx);
    });
    carouselStage.addEventListener("mouseup", (e) => {
      if (!mouseDown) return;
      mouseDown = false;
      const dx = e.clientX - mouseStartX;
      // Re-enable transition for snap-back
      carouselStage.querySelectorAll(".cover-card").forEach((c) => {
        c.style.transition = "";
      });
      if (Math.abs(dx) > 40) {
        if (carouselFiltered.length > 0) {
          if (dx < 0) {
            carouselIndex = Math.min(carouselIndex + 1, carouselFiltered.length - 1);
          } else {
            carouselIndex = Math.max(carouselIndex - 1, 0);
          }
          layoutCarousel(0, false);
          updateHeroAndDots(carouselFiltered);
        }
      } else {
        // Snap back
        layoutCarousel(0, false);
      }
    });
    carouselStage.addEventListener("mouseleave", () => {
      if (mouseDown) {
        mouseDown = false;
        carouselStage.querySelectorAll(".cover-card").forEach((c) => {
          c.style.transition = "";
        });
        renderCarousel(carouselFiltered);
      }
    });
  }

  // Live drag: moves cards in real-time following the finger.
  // dragPx > 0 = dragging right (prev), dragPx < 0 = dragging left (next).
  function applyDragOffset(games, dragPx) {
    if (!games || games.length === 0) return;
    pendingDragPx = dragPx;
    if (dragFrame) return;
    // Coalesce high-frequency touchmove/mousemove events to one compositor
    // update per display frame instead of doing layout work for every event.
    dragFrame = requestAnimationFrame(() => {
      dragFrame = 0;
      layoutCarousel(pendingDragPx, true);
    });
  }

  // Compute and apply transform/opacity/zIndex for every card.
  // Based on "Anatomy of Cover Flow" (godui.design):
  // - Telescoping position: first unit full spacing, rest 55% spacing
  // - rotateY clamped to Â±52deg max
  // - translateZ pushes far cards back for depth
  // - Only compositor-friendly props change (x, rotateY, z, scale, opacity)
  // - Infinite wrap: with N games, offsets wrap modulo N so cards appear
  //   on both sides even with only 2 games.
  function layoutCarousel(dragPx, noTransition) {
    const cards = carouselStage.querySelectorAll(".cover-card");
    if (!cards.length) return;
    // M = jumlah kartu di ring (untuk < 3 game kartu diulang); center = slot kartu aktif.
    const N = carouselFiltered.length;
    const center = carouselIndex;
    const SPACING = 120;
    const dragInSlots = dragPx / SPACING;
    // Mentok di kiri dan kanan: tidak ada looping. Di ujung, geser hanya dengan efek karet.
    let clampedDrag = dragInSlots;
    if (carouselIndex === 0 && dragInSlots > 0) clampedDrag = dragInSlots * 0.3;
    if (carouselIndex === N - 1 && dragInSlots < 0) clampedDrag = dragInSlots * 0.3;
    cards.forEach((card) => {
      card.style.transition = noTransition ? "none" : "";
      const slot = parseInt(card.dataset.slot, 10);
      const offset = slot - center + clampedDrag;
      const abs = Math.abs(offset);
      const sign = offset > 0 ? 1 : (offset < 0 ? -1 : 0);
      // Telescoping X: first unit full spacing, rest compressed to 55%
      const near = Math.min(abs, 1);
      const far = Math.max(abs - 1, 0);
      const x = sign * (near * SPACING + far * SPACING * 0.55);
      // Clamped rotateY: center=0, sides capped at Â±52deg
      const rotateY = -Math.max(-1, Math.min(1, offset)) * 52;
      // translateZ: push far cards back (max 3 units)
      const z = -Math.min(abs, 3) * 60;
      // Scale: center=1, sides shrink by 8% per unit (max 3)
      const scale = 1 - Math.min(abs, 3) * 0.08;
      // Opacity: center=1, sides fade
      const opacity = abs > 2.5 ? 0 : (1 - Math.min(abs, 2.5) * 0.25);
      const zIndex = 20 - Math.round(abs);
      card.style.transform = `translate3d(${x}px, 0, ${z}px) rotateY(${rotateY}deg) scale(${scale})`;
      card.style.opacity = String(opacity);
      card.style.zIndex = String(zIndex);
      if (abs < 0.5) {
        card.classList.add("cover-card-active");
      } else {
        card.classList.remove("cover-card-active");
      }
    });
  }

  function renderCarousel(games) {
    if (!carouselStage || !carouselDots) return;
    if (!games || games.length === 0) {
      carouselStage.innerHTML = "";
      carouselDots.innerHTML = "";
      return;
    }

    if (carouselIndex >= games.length) carouselIndex = 0;

    // Ring kartu: untuk < 3 game, kartu diulang supaya tetangga selalu tampil di kiri dan kanan.
    const N = games.length;
    const M = N;
    carouselStage.dataset.base = "0";

    // Build DOM only if card count changed (avoids re-creating elements
    // so CSS transitions can animate between states).
    const existing = carouselStage.querySelectorAll(".cover-card");
    if (existing.length !== M) {
      carouselStage.innerHTML = Array.from({ length: M }, (_, slot) => {
        const idx = slot % N;
        const game = games[idx];
        const d = buildGameCardData(game);
        const presetClass = escapeHtml(String(d.currentPreset || "BALANCED").toLowerCase());
        return `
          <div class="cover-card"
               data-pkg="${escapeHtml(game.pkg || "")}"
               data-idx="${idx}"
               data-slot="${slot}"
               style="--tile-hue: ${Number(d.hue) || 0};">
            <div class="game-tile-top">
              <span class="game-tile-source ${escapeHtml(d.sourceClass)}">${escapeHtml(d.sourceLabel)}</span>
              <span class="game-tile-preset preset-badge preset-badge-${presetClass}">${escapeHtml(d.currentPreset)}</span>
            </div>
            <div class="game-tile-initial">${escapeHtml(d.initial)}</div>
            <div class="game-tile-bottom">
              <div class="game-tile-title">${escapeHtml(game.name || "")}</div>
              <div class="game-tile-sub">${escapeHtml(game.pkg || "")}</div>
            </div>
          </div>
        `;
      }).join("");

      // Bind click on cover cards once.
      carouselStage.querySelectorAll(".cover-card").forEach((card) => {
        card.addEventListener("click", (e) => {
          if (e.target.closest("button,input,select")) return;
          if (swipeMoved) return;
          // Kartu aktif membuka detail; kartu lain memindahkan carousel ke sana.
          const slot = parseInt(card.dataset.slot, 10);
          const center = carouselIndex;
          if (slot === center) {
            openGameDetail(card.dataset.pkg);
          } else {
            carouselIndex = parseInt(card.dataset.idx, 10);
            layoutCarousel(0, false);
            updateHeroAndDots(carouselFiltered);
          }
        });
      });
      bindGameCardEvents(carouselStage);
      carouselStage.querySelectorAll(".cover-card").forEach((card) => {
        hydrateGameArt(card, card.dataset.pkg);
      });
    } else {
      // Update card content/data in-place (game list same length but
      // might have different packages after rescan).
      carouselStage.querySelectorAll(".cover-card").forEach((card, slot) => {
        const idx = slot % N;
        const game = games[idx];
        card.dataset.slot = slot;
        const d = buildGameCardData(game);
        card.dataset.pkg = game.pkg;
        card.style.setProperty("--tile-hue", d.hue);
        card.querySelector(".game-tile-source").className = "game-tile-source " + d.sourceClass;
        card.querySelector(".game-tile-source").textContent = d.sourceLabel;
        const preset = card.querySelector(".game-tile-preset");
        preset.textContent = d.currentPreset;
        preset.className = "game-tile-preset preset-badge preset-badge-" + d.currentPreset.toLowerCase();
        card.querySelector(".game-tile-initial").textContent = d.initial;
        card.querySelector(".game-tile-title").textContent = game.name;
        card.querySelector(".game-tile-sub").textContent = game.pkg;
        hydrateGameArt(card, game.pkg);
      });
    }

    // Apply transforms with transition (animated snap)
    layoutCarousel(0, false);
    updateHeroAndDots(games);
  }

  function updateHeroAndDots(games) {
    // Update hero showcase
    const activeGame = games[carouselIndex];
    if (activeGame) {
      const d = buildGameCardData(activeGame);
      if (carouselHero) carouselHero.style.setProperty("--tile-hue", d.hue);
      if (carouselHeroTitle) carouselHeroTitle.textContent = activeGame.name || activeGame.pkg;
      if (carouselHeroSub) carouselHeroSub.textContent = activeGame.pkg;
      if (carouselHeroPreset) {
        carouselHeroPreset.textContent = d.currentPreset;
        carouselHeroPreset.className = "carousel-hero-preset preset-badge preset-badge-" + d.currentPreset.toLowerCase();
      }
      if (carouselHeroPlay) carouselHeroPlay.dataset.pkg = activeGame.pkg;
    }

    carouselDots.innerHTML = games.map((_, idx) => `
      <button class="carousel-dot ${idx === carouselIndex ? "active" : ""}" data-idx="${idx}" aria-label="Go to game ${idx + 1}"></button>
    `).join("");

    carouselDots.querySelectorAll(".carousel-dot").forEach((dot) => {
      dot.addEventListener("click", () => {
        carouselIndex = parseInt(dot.dataset.idx, 10);
        layoutCarousel(0, false);
        updateHeroAndDots(games);
      });
    });

    // Hero actions are bound once during initialization. Rebinding here on
    // every swipe used to stack click handlers and launch/open detail multiple times.
  }

  function setGamesViewMode(mode) {
    gamesViewMode = mode;
    if (mode === "carousel") {
      if (gamesCarouselView) gamesCarouselView.classList.remove("hidden");
      gamesContainer.classList.add("hidden");
      if (btnViewToggle) {
        btnViewToggle.innerHTML = viewToggleIcons.grid;
        btnViewToggle.dataset.mode = "carousel";
      }
      renderCarousel(carouselFiltered.length ? carouselFiltered : allGames);
    } else {
      if (gamesCarouselView) gamesCarouselView.classList.add("hidden");
      gamesContainer.classList.remove("hidden");
      if (btnViewToggle) {
        btnViewToggle.innerHTML = viewToggleIcons.carousel;
        btnViewToggle.dataset.mode = "grid";
      }
    }
  }

  const viewToggleIcons = {
    grid: '<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/></svg>',
    carousel: '<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="3" width="12" height="18" rx="2.5"/><path d="M2.5 8v8M21.5 8v8"/></svg>'
  };

  function applyFilter() {
    renderGamesList(allGames);
  }

  const gamesListView = document.getElementById("games-list-view");
  const gameDetailView = document.getElementById("game-detail-view");
  let selectedGamePkg = "";

  // Cat detail game tanpa memuat ulang laporan/ekspor/render-scale/art.
  function paintGameDetailHeader(game, opts) {
    if (!game) return;
    document.documentElement.dataset.profile = (game.preset || "balanced").toLowerCase();
    const icon = document.getElementById("detail-game-icon");
    const name = document.getElementById("detail-game-name");
    const p = document.getElementById("detail-game-pkg");
    if (!opts || !opts.keepArt) {
      if (icon) icon.textContent = (game.name || "?").trim().charAt(0).toUpperCase();
      if (icon) icon.classList.remove("has-art");
    }
    if (name) name.textContent = game.name || game.pkg;
    if (p) p.textContent = game.pkg;
    const bbrBtn = document.getElementById("btn-detail-bbr");
    const bbrDesc = document.getElementById("bbr-status-desc");
    const isBbr = !!game.auto_bbr;
    if (bbrBtn) {
      bbrBtn.textContent = isBbr ? "BBR ON" : "BBR OFF";
      bbrBtn.classList.toggle("on", isBbr);
      bbrBtn.classList.toggle("off", !isBbr);
    }
    if (bbrDesc) bbrDesc.textContent = isBbr ? "Applied on launch â€¢ Restored on exit" : "Kernel support verified â€¢ Off";
    document.querySelectorAll(".detail-preset").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.preset === (game.preset || "").toLowerCase());
    });
  }

  function openGameDetail(pkg) {
    const game = (allGames || []).find((g) => g.pkg === pkg);
    if (!game) return;
    selectedGamePkg = pkg;
    paintGameDetailHeader(game);
    if (gamesListView) gamesListView.classList.add("hidden");
    if (addGameModal) addGameModal.classList.add("hidden");
    if (gameDetailView) gameDetailView.classList.remove("hidden");
    setReportsExpanded(false);
    setExportsExpanded(false);
    loadGameReports(pkg);
    loadGameExports(pkg);
    loadRenderScale(pkg);
    loadAutoBypass(pkg);
    requestGameArt(pkg);
    paintGameArt(pkg);
  }

  function closeGameDetail() {
    selectedGamePkg = "";
    if (gameDetailView) gameDetailView.classList.add("hidden");
    if (gamesListView) gamesListView.classList.remove("hidden");
  }

  document.getElementById("btn-close-game-detail")?.addEventListener("click", closeGameDetail);
  document.getElementById("btn-toggle-reports")?.addEventListener("click", () => {
    setReportsExpanded(!reportsExpanded);
  });
  document.getElementById("btn-toggle-exports")?.addEventListener("click", () => {
    setExportsExpanded(!exportsExpanded);
  });

  // Simpan hasil set_game_profile dari respons daemon tanpa reload halaman penuh.
  async function updateDetailProfile(pkg, preset, autoBbr) {
    if (!pkg) return false;
    const res = await sendSocketCmd(`set_game_profile ${pkg} ${preset} ${autoBbr ? "1" : "0"}`);
    if (!cmdSucceeded(res)) {
      showToast("Profil gagal disimpan: " + cmdErrorMessage(res));
      return false;
    }
    const data = parseCmdResult(res);
    if (data && Array.isArray(data.games)) {
      allGames = data.games;
      if (gamesContainer) renderGamesList(allGames);
    } else {
      const g = (allGames || []).find((x) => x.pkg === pkg);
      if (g) {
        g.preset = preset;
        g.auto_bbr = !!autoBbr;
      }
    }
    if (selectedGamePkg === pkg) {
      const game = (allGames || []).find((x) => x.pkg === pkg);
      if (game) paintGameDetailHeader(game, { keepArt: true });
    }
    return true;
  }

  function setDetailBusy(busy) {
    document.querySelectorAll(".detail-preset, #btn-detail-bbr").forEach((btn) => {
      if (btn.dataset.baseDisabled === undefined) {
        btn.dataset.baseDisabled = btn.disabled ? "1" : "0";
      }
      btn.disabled = busy || btn.dataset.baseDisabled === "1";
    });
  }

  document.querySelectorAll(".detail-preset").forEach((btn) => {
    btn.addEventListener("click", async () => {
      if (!selectedGamePkg) return;
      const pkg = selectedGamePkg;
      const preset = btn.dataset.preset.toUpperCase();
      const game = (allGames || []).find((g) => g.pkg === pkg);
      setDetailBusy(true);
      await updateDetailProfile(pkg, preset, !!(game && game.auto_bbr));
      setDetailBusy(false);
    });
  });

  document.getElementById("btn-detail-bbr")?.addEventListener("click", async () => {
    if (!selectedGamePkg) return;
    const pkg = selectedGamePkg;
    const game = (allGames || []).find((g) => g.pkg === pkg);
    if (!game) return;
    const preset = (game.preset || "BALANCED").toUpperCase();
    setDetailBusy(true);
    await updateDetailProfile(pkg, preset, !game.auto_bbr);
    setDetailBusy(false);
  });

  document.querySelectorAll(".detail-scale").forEach((btn) => {
    btn.addEventListener("click", async () => {
      if (!selectedGamePkg || renderScaleLoading || !renderStatus?.supported) return;
      const pkg = selectedGamePkg;
      const mode = btn.dataset.scale;
      const group = document.getElementById("detail-scale-group");
      group?.querySelectorAll(".detail-scale").forEach((b) => (b.disabled = true));
      renderScaleLoading = true;
      const raw = await sendSocketCmd(`set_render_scale ${pkg} ${mode}`);
      renderScaleLoading = false;
      const j = parseCmdResult(raw);
      const ok = !!(j && String(j.status || "").toLowerCase() === "ok");
      if (ok && j.render) {
        renderStatus = j.render;
      } else if (pkg === selectedGamePkg) {
        showToast("Render scale gagal: " + cmdErrorMessage(raw));
      }
      if (pkg === selectedGamePkg) paintRenderScale(pkg);
    });
  });

  document.getElementById("btn-detail-launch")?.addEventListener("click", async (e) => {
    if (!selectedGamePkg) return;
    const btn = e.currentTarget;
    const pkg = selectedGamePkg;
    const game = (allGames || []).find((g) => g.pkg === pkg);
    const preset = (game?.preset || "BALANCED").toUpperCase();
    btn.disabled = true;
    btn.textContent = "APPLYING...";
    // Kirim pkg eksplisit: daemon memakai preset game ini, bukan game foreground.
    const res = await sendSocketCmd(`apply_preset ${preset} ${pkg}`);
    const j = parseCmdResult(res);
    const state = (j && String(j.status || "").toLowerCase()) || "fail";
    const gameName = game?.name || pkg;
    if (state === "ok") {
      btn.textContent = "âœ“ PROFILE APPLIED";
      showToast(`Profil ${preset} diterapkan ke ${gameName}.`);
    } else if (state === "saved" || state === "idle") {
      btn.textContent = "âœ“ SAVED FOR NEXT LAUNCH";
      showToast(`Profil ${preset} disimpan; berlaku saat ${gameName} diluncurkan.`);
    } else {
      btn.textContent = "âœ• APPLY FAILED";
      showToast("Apply gagal: " + cmdErrorMessage(res));
    }
    setTimeout(() => {
      btn.disabled = false;
      btn.textContent = "Apply Profile";
    }, 2200);
  });

  document.getElementById("btn-detail-remove")?.addEventListener("click", async () => {
    if (!selectedGamePkg) return;
    const res = await sendSocketCmd(`remove_game ${selectedGamePkg}`);
    let ok = false;
    try {
      const data = JSON.parse(res);
      if (data.status === "ok" && data.games) {
        allGames = data.games;
        ok = true;
      }
    } catch (e) {}
    closeGameDetail();
    applyFilter();
    showToast(ok ? "Game removed from library" : "Failed to remove game");
  });

  async function loadGames() {
    if (previewMode) {
      allGames = [
        { pkg: "com.tencent.ig", name: "PUBG Mobile", source: "builtin", profile: "Booster 572M â€¢ CPU4 1.50G", auto_bbr: true, preset: "PERFORMANCE" },
        { pkg: "com.mobile.legends", name: "Mobile Legends: Bang Bang", source: "builtin", profile: "Booster 455M â€¢ CPU4 1.35G", auto_bbr: false, preset: "BALANCED" },
        { pkg: "com.dts.freefireth", name: "Free Fire", source: "auto", profile: "Dynamic 385M â€¢ CPU4 1.25G", auto_bbr: false, preset: "BATTERY" },
        { pkg: "com.miHoYo.Yuanshen", name: "Genshin Impact", source: "manual", profile: "Booster 683M â€¢ CPU4 1.50G", auto_bbr: true, preset: "ESPORTS" }
      ];
      applyFilter();
      return;
    }
    const res = await sendSocketCmd("list_games");
    if (res) {
      try {
        const data = JSON.parse(res);
        if (Array.isArray(data)) {
          allGames = data;
          applyFilter();
          return;
        }
      } catch (e) {
        console.error("parse games error:", e);
      }
    }
    // Daemon offline: do not show fake or uninstalled game entries.
    allGames = [];
    if (gamesContainer) {
      gamesContainer.innerHTML = `
      <div class="empty-state">
        <span class="empty-state-glyph" aria-hidden="true">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
            <path d="M12 7v6M9 11h6"/>
            <path d="M6.5 4h11A2.5 2.5 0 0 1 20 6.5v11a2.5 2.5 0 0 1-2.5 2.5h-11A2.5 2.5 0 0 1 4 17.5v-11A2.5 2.5 0 0 1 6.5 4z"/>
          </svg>
        </span>
        <p class="empty-state-title">Daemon offline</p>
        <p class="empty-state-desc">Start <code>secretod</code> on the device. This screen reconnects on its own.</p>
      </div>`;
    }
  }

  async function loadInstalledApps() {
    if (installedApps.length > 0) {
      populateAppSelect();
      return;
    }
    // Prefer native bridge (PackageManager) for real app labels
    if (window._nativeBridge && typeof window._nativeBridge.getInstalledApps === "function") {
      try {
        const raw = window._nativeBridge.getInstalledApps();
        if (raw) {
          const apps = JSON.parse(raw);
          if (Array.isArray(apps) && apps.length > 0) {
            installedApps = apps.map((a) => ({ pkg: a.pkg, label: a.label || a.pkg }));
            populateAppSelect();
            return;
          }
        }
      } catch (e) {
        console.error("native getInstalledApps error:", e);
      }
    }
    // Fallback: daemon list_installed_apps
    const res = await sendSocketCmd("list_installed_apps");
    if (res) {
      try {
        const apps = JSON.parse(res);
        if (Array.isArray(apps)) {
          installedApps = apps.map((a) => {
            if (typeof a === "string") return { pkg: a, label: a };
            return { pkg: a.pkg, label: a.label || a.pkg };
          });
          populateAppSelect();
        }
      } catch (e) {
        console.error("parse installed apps error:", e);
      }
    }
  }

  function populateAppSelect() {
    if (!installedAppsSelect) return;
    installedAppsSelect.innerHTML = '<option value="">-- Select app --</option>';
    installedApps.forEach((app) => {
      const opt = document.createElement("option");
      opt.value = app.pkg;
      opt.textContent = app.label && app.label !== app.pkg
        ? `${app.label} (${app.pkg})`
        : app.pkg;
      installedAppsSelect.appendChild(opt);
    });
  }

  // Scan device button
  btnScanGames?.addEventListener("click", async () => {
    btnScanGames.disabled = true;
    const res = await sendSocketCmd("scan_games");
    btnScanGames.disabled = false;
    if (res) {
      try {
        const data = JSON.parse(res);
        if (data.games) {
          allGames = data.games;
          applyFilter();
          showToast("Game library refreshed");
          return;
        }
      } catch (e) {
        console.error("scan parse error:", e);
      }
    }
    await loadGames();
    showToast("Game library refreshed");
  });

  // Toggle Add Modal
  let addModalReturnFocus = null;
  function openAddGameModal() {
    if (!addGameModal) return;
    addModalReturnFocus = document.activeElement;
    addGameModal.classList.remove("hidden");
    loadInstalledApps();
    setTimeout(() => { try { customPkgInput?.focus(); } catch (e) {} }, 50);
  }
  function closeAddGameModal() {
    if (!addGameModal) return;
    addGameModal.classList.add("hidden");
    try { addModalReturnFocus?.focus?.(); } catch (e) {}
    addModalReturnFocus = null;
  }
  btnToggleAddDrawer?.addEventListener("click", () => {
    if (addGameModal?.classList.contains("hidden")) openAddGameModal();
    else closeAddGameModal();
  });

  btnCancelAddGame?.addEventListener("click", closeAddGameModal);

  // Tapping the backdrop closes the sheet.
  addGameModal?.addEventListener("click", (e) => {
    if (e.target === addGameModal) closeAddGameModal();
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      if (addGameModal && !addGameModal.classList.contains("hidden")) closeAddGameModal();
      if (typeof closeExportModal === "function") closeExportModal();
    }
  });

  installedAppsSelect?.addEventListener("change", () => {
    if (installedAppsSelect.value) {
      customPkgInput.value = installedAppsSelect.value;
    }
  });

  btnSubmitAddGame?.addEventListener("click", async () => {
    const pkg = (customPkgInput?.value || "").trim();
    if (!pkg) {
      showToast("Enter a package name first.");
      return;
    }
    btnSubmitAddGame.disabled = true;
    btnSubmitAddGame.textContent = "Saving...";
    const res = await sendSocketCmd(`add_game ${pkg}`);
    btnSubmitAddGame.disabled = false;
    btnSubmitAddGame.textContent = "Add game";
    if (res) {
      try {
        const data = JSON.parse(res);
        if (data.status === "ok" && data.games) {
          allGames = data.games;
          applyFilter();
          customPkgInput.value = "";
          installedAppsSelect.value = "";
          addGameModal?.classList.add("hidden");
          showToast("Game added successfully.");
          return;
        } else if (data.status === "error") {
          showToast(`Failed: ${data.message}`);
          return;
        }
      } catch (e) {
        console.error("add game parse error:", e);
      }
    }
    await loadGames();
    addGameModal?.classList.add("hidden");
    showToast("Game added.");
  });

  // View mode toggle (grid <-> carousel)
  if (btnViewToggle) {
    btnViewToggle.innerHTML = viewToggleIcons.carousel;
    btnViewToggle.dataset.mode = "grid";
    btnViewToggle.addEventListener("click", () => {
      setGamesViewMode(btnViewToggle.dataset.mode === "grid" ? "carousel" : "grid");
    });
  }

  // Bind carousel swipe gestures (safe to call once; stage re-renders but
  // the touch listeners live on the parent element).
  bindCarouselSwipe();

  // Bind carousel hero actions once; updateHeroAndDots only updates state.
  carouselHeroPlay?.addEventListener("click", () => {
    const pkg = carouselHeroPlay.dataset.pkg;
    if (!pkg) return;
    if (window._nativeBridge && typeof window._nativeBridge.launchGame === "function") {
      window._nativeBridge.launchGame(pkg);
    } else {
      showToast("Could not launch game. Make sure it is installed.");
    }
  });
  carouselHeroTune?.addEventListener("click", () => {
    const activeCard = carouselStage?.querySelector(".cover-card-active");
    if (activeCard) openGameDetail(activeCard.dataset.pkg);
  });

  // Initial load of games
  loadGames();

  // ==========================================
  // ACTION BUTTONS (Boost, Network, Safety)
  // ==========================================

  // Action: Quick Gaming Dock
  let bypassActive = false;
  // Keep quick toggles in sync with the daemon snapshot, so a reopen
  // always reflects the real last state instead of a hardcoded default.
  function renderBypassState() {
    if (btnQuickBypass) {
      btnQuickBypass.classList.toggle("active", bypassActive);
      btnQuickBypass.setAttribute("role", "switch");
      btnQuickBypass.setAttribute("aria-checked", bypassActive ? "true" : "false");
    }
    if (lblQuickBypass) lblQuickBypass.textContent = bypassActive ? "PASSTHROUGH" : "BYPASS CHG";
  }
  function renderDndState() {
    if (btnQuickDnd) {
      btnQuickDnd.classList.toggle("active", dndActive);
      btnQuickDnd.setAttribute("role", "switch");
      btnQuickDnd.setAttribute("aria-checked", dndActive ? "true" : "false");
    }
    if (lblQuickDnd) lblQuickDnd.textContent = dndActive ? "FOCUS DND" : "NOTIF ON";
  }
  if (btnQuickBypass) {
    btnQuickBypass.addEventListener("click", async () => {
      const target = !bypassActive;
      btnQuickBypass.disabled = true;
      const res = await sendSocketCmd(`set_bypass_charge ${target ? 1 : 0}`);
      btnQuickBypass.disabled = false;
      if (!cmdSucceeded(res)) {
        renderBypassState();
        showToast("Bypass gagal: " + cmdErrorMessage(res));
        return;
      }
      const j = parseCmdResult(res);
      bypassActive = j && typeof j.bypass === "boolean" ? j.bypass : target;
      renderBypassState();
    });
  }

  let dndActive = true;
  if (btnQuickDnd) {
    btnQuickDnd.addEventListener("click", async () => {
      const target = !dndActive;
      btnQuickDnd.disabled = true;
      const res = await sendSocketCmd(`set_heads_up ${target ? 0 : 1}`);
      btnQuickDnd.disabled = false;
      if (!cmdSucceeded(res)) {
        renderDndState();
        showToast("DND gagal: " + cmdErrorMessage(res));
        return;
      }
      const j = parseCmdResult(res);
      dndActive = j && j.heads_up != null ? String(j.heads_up) === "0" : target;
      renderDndState();
    });
  }

  if (btnQuickGosWeb) {
    btnQuickGosWeb.addEventListener("click", async () => {
      const targetDisable = !btnQuickGosWeb.classList.contains("active");
      btnQuickGosWeb.disabled = true;
      const res = await sendSocketCmd(targetDisable ? "gos_disable" : "gos_restore");
      btnQuickGosWeb.disabled = false;
      if (!cmdSucceeded(res)) {
        showToast("GOS gagal: " + cmdErrorMessage(res));
        refreshGosStatus();
        return;
      }
      btnQuickGosWeb.classList.toggle("active", targetDisable);
      btnQuickGosWeb.setAttribute("role", "switch");
      btnQuickGosWeb.setAttribute("aria-checked", targetDisable ? "true" : "false");
      if (lblQuickGosWeb) lblQuickGosWeb.textContent = targetDisable ? "GOS KILLED" : "GOS BYPASS";
      setTimeout(refreshGosStatus, 300);
    });
  }

  // KernelSU root handshake: su -c id lewat bridge app (UID app).
  // Prompt Superuser muncul sekali; setelah diizinkan, app terdaftar di
  // daftar Superuser KernelSU dan pemanggilan berikutnya senyap.
  const btnKsuRoot = document.getElementById("btn-ksu-root");
  // Pulihkan status root dari terakhir kali berhasil (tanpa memicu dialog su).
  (function restoreRootState() {
    let granted = false;
    try { granted = localStorage.getItem("sg_root_granted") === "1"; } catch (e) {}
    if (!granted) return;
    const badge = document.getElementById("ksu-badge");
    const st = document.getElementById("ksu-status");
    if (badge) { badge.textContent = "GRANTED"; badge.className = "badge active"; }
    if (st) st.textContent = "Status: root sudah diberikan.";
    const btn = document.getElementById("btn-ksu-root");
    if (btn) { btn.disabled = true; btn.textContent = "Root granted"; }
  })();
  if (btnKsuRoot) {
    btnKsuRoot.addEventListener("click", async () => {
      const badge = document.getElementById("ksu-badge");
      const st = document.getElementById("ksu-status");
      if (badge) badge.textContent = "REQUESTING";
      if (btnKsuRoot.disabled === true) return;
      btnKsuRoot.disabled = true;
      let out = "";
      try { out = await window._nativeBridge.requestRoot(); } catch (e) { out = "error: " + e; }
      btnKsuRoot.disabled = false;
      const ok = typeof out === "string" && out.startsWith("uid=0");
      try { localStorage.setItem("sg_root_granted", ok ? "1" : "0"); } catch (e) {}
      btnKsuRoot.disabled = ok;
      btnKsuRoot.textContent = ok ? "Root granted" : "Request root access";
      if (badge) badge.textContent = ok ? "GRANTED" : "NOT GRANTED";
      if (st) st.textContent = ok
        ? "Status: root diberikan - app terdaftar di Superuser KernelSU"
        : "Status: belum diizinkan - tekan lagi lalu izinkan dialog KernelSU";
    });
  }

  let presetBusy = false;
  if (presetSegmentBtns && presetSegmentBtns.length) {
    presetSegmentBtns.forEach(btn => {
      btn.addEventListener("click", async () => {
        const targetPreset = btn.getAttribute("data-preset");
        const prevBtn = document.querySelector(".preset-segment-btn.active");
        const prevPreset = (prevBtn?.getAttribute("data-preset") || "BALANCED").toUpperCase();
        if (presetBusy || targetPreset === prevPreset) return;
        presetBusy = true;
        presetSegmentBtns.forEach(b => (b.disabled = true));
        paintPresetSegments(targetPreset);
        if (heroPresetTag) heroPresetTag.textContent = targetPreset;
        let ok = false;
        let errMsg = "";
        if (currentForegroundPkg) {
          // Preserve the selected game's stored BBR setting when changing its
          // preset; omitting auto_bbr made the daemon reset it silently.
          const game = (allGames || []).find((x) => x.pkg === currentForegroundPkg);
          const autoBbr = !!(game && game.auto_bbr);
          const res = await sendSocketCmd(`set_game_profile ${currentForegroundPkg} ${targetPreset} ${autoBbr ? "1" : "0"}`);
          ok = cmdSucceeded(res);
          errMsg = cmdErrorMessage(res);
          if (ok && game) {
            // Optimistic local cache; re-find after await so a concurrent
            // allGames replacement (detail toggle/refresh) cannot be clobbered.
            const live = (allGames || []).find((x) => x.pkg === currentForegroundPkg);
            if (live) live.preset = targetPreset;
            if (selectedGamePkg === currentForegroundPkg && live) {
              paintGameDetailHeader(live, { keepArt: true });
            }
          }
        } else {
          // Tanpa game di depan: simpan sebagai preset global (persisten, dibaca lagi saat app dibuka).
          const mode = PRESET_MODE[targetPreset];
          if (mode) {
            const res = await sendSocketCmd(`set_global_preset ${mode}`);
            ok = cmdSucceeded(res);
            errMsg = cmdErrorMessage(res);
          }
        }
        if (ok) {
          if (!currentForegroundPkg) globalPreset = targetPreset;
        } else {
          paintPresetSegments(prevPreset);
          if (heroPresetTag) heroPresetTag.textContent = prevPreset;
          showToast("Preset gagal: " + errMsg);
        }
        presetBusy = false;
        presetSegmentBtns.forEach(b => (b.disabled = false));
      });
    });
  }

  // Action: Network BBR & Stock
  const btnNetStock = document.getElementById("btn-net-stock");
  btnNetStock?.addEventListener("click", async () => {
    btnNetStock.textContent = "APPLYING...";
    await sendSocketCmd("net_restore");
    setTimeout(() => (btnNetStock.textContent = "Stock (Westwood)"), 1000);
  });

  const btnNetBbr = document.getElementById("btn-net-bbr");
  btnNetBbr?.addEventListener("click", async () => {
    btnNetBbr.textContent = "APPLYING...";
    await sendSocketCmd("net_apply_bbr");
    setTimeout(() => (btnNetBbr.textContent = "Enable BBR"), 1000);
  });

  // Action: Network Command Center (Ping Engine)
  let activeTarget = "1.1.1.1";
  const pingSamplesHistory = [];
  const MAX_PING_SAMPLES = 30;

  const netTargetDisplay = document.getElementById("net-target-display");
  const netHealthBadge = document.getElementById("net-health-badge");
  const netLiveJitter = document.getElementById("net-live-jitter");
  const netPingCanvas = document.getElementById("net-ping-canvas");
  const pingCircleEl = document.getElementById("ping-circle-el");

  const statMin = document.getElementById("stat-min");
  const statAvg = document.getElementById("stat-avg");
  const statMax = document.getElementById("stat-max");
  const statJitter = document.getElementById("stat-jitter");
  const statP50 = document.getElementById("stat-p50");
  const statP95 = document.getElementById("stat-p95");
  const statP99 = document.getElementById("stat-p99");
  const statLoss = document.getElementById("stat-loss");

  const chipGwVal = document.getElementById("chip-gw-val");
  const chipCfVal = document.getElementById("chip-cf-val");
  const chipGgVal = document.getElementById("chip-gg-val");
  const chipCustomVal = document.getElementById("chip-custom-val");

  const btnMultiPing = document.getElementById("btn-multi-ping");
  const multiPingRows = document.querySelectorAll(".multi-ping-row");
  const mpRefs = {
    gateway: {
      host: document.getElementById("mp-gw-host"),
      val: document.getElementById("mp-gw-val"),
      sub: document.getElementById("mp-gw-sub"),
    },
    cloudflare: {
      host: document.getElementById("mp-cf-host"),
      val: document.getElementById("mp-cf-val"),
      sub: document.getElementById("mp-cf-sub"),
    },
    google: {
      host: document.getElementById("mp-gg-host"),
      val: document.getElementById("mp-gg-val"),
      sub: document.getElementById("mp-gg-sub"),
    },
    custom: {
      host: document.getElementById("mp-custom-host"),
      val: document.getElementById("mp-custom-val"),
      sub: document.getElementById("mp-custom-sub"),
    },
  };
  let gatewayHost = "192.168.1.1";
  let lastMultiPing = null;
  let multiPingDone = false;
  let activeMultiKey = "gateway";

  const customTargetBox = document.getElementById("custom-target-box");
  const customTargetInput = document.getElementById("custom-target-input");
  const btnSetCustomTarget = document.getElementById("btn-set-custom-target");

  const targetChips = document.querySelectorAll(".target-chip");
  targetChips.forEach((chip) => {
    chip.addEventListener("click", () => {
      targetChips.forEach((c) => c.classList.remove("active"));
      chip.classList.add("active");
      const targetType = chip.dataset.target;
      if (targetType === "custom") {
        customTargetBox.classList.remove("hidden");
        if (customTargetInput.value.trim()) {
          activeTarget = customTargetInput.value.trim();
        }
      } else {
        customTargetBox.classList.add("hidden");
        if (targetType === "gw") {
          activeTarget = gatewayHost;
        } else {
          activeTarget = targetType;
        }
      }
      if (netTargetDisplay) netTargetDisplay.textContent = activeTarget;
      runProbe(activeTarget, 3);
    });
  });

  btnSetCustomTarget?.addEventListener("click", () => {
    const customHost = customTargetInput.value.trim();
    if (customHost) {
      activeTarget = customHost;
      try { localStorage.setItem("sg_custom_target", customHost); } catch (e) {}
      if (netTargetDisplay) netTargetDisplay.textContent = activeTarget;
      runProbe(activeTarget, 3);
    }
  });

  function renderPingTimeline(samples) {
    if (!netPingCanvas) return;
    const ctx = netPingCanvas.getContext("2d");
    if (!ctx) return;

    const dpr = window.devicePixelRatio || 1;
    const rect = netPingCanvas.getBoundingClientRect();
    const w = rect.width || 280;
    const h = 60;

    if (netPingCanvas.width !== Math.floor(w * dpr) || netPingCanvas.height !== Math.floor(h * dpr)) {
      netPingCanvas.width = Math.floor(w * dpr);
      netPingCanvas.height = Math.floor(h * dpr);
    }

    ctx.save();
    ctx.scale(dpr, dpr);
    ctx.clearRect(0, 0, w, h);

    if (!samples || samples.length === 0) {
      ctx.fillStyle = "rgba(255, 255, 255, 0.2)";
      ctx.font = "10px monospace";
      ctx.textAlign = "center";
      ctx.fillText("No ping samples yet", w / 2, h / 2 + 3);
      ctx.restore();
      return;
    }

    const maxPing = Math.max(80, ...samples) * 1.15;
    const step = w / Math.max(samples.length - 1, 1);

    // 50ms reference line
    const ref50Y = h - (50 / maxPing) * (h - 10);
    ctx.strokeStyle = "rgba(255, 176, 32, 0.3)";
    ctx.lineWidth = 1;
    ctx.setLineDash([3, 3]);
    ctx.beginPath();
    ctx.moveTo(0, ref50Y);
    ctx.lineTo(w, ref50Y);
    ctx.stroke();
    ctx.setLineDash([]);

    // Path
    ctx.beginPath();
    samples.forEach((val, idx) => {
      const x = idx * step;
      const y = h - (val / maxPing) * (h - 10);
      if (idx === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    });
    ctx.strokeStyle = "#00e5ff";
    ctx.lineWidth = 2;
    ctx.stroke();

    // Sample dots
    samples.forEach((val, idx) => {
      const x = idx * step;
      const y = h - (val / maxPing) * (h - 10);
      ctx.fillStyle = val < 35 ? "#00e676" : val < 75 ? "#ffb020" : "#ff4d5e";
      ctx.beginPath();
      ctx.arc(x, y, 3, 0, Math.PI * 2);
      ctx.fill();
    });

    ctx.restore();
  }

  const netPingValEl = document.getElementById("net-ping-val");

  function setActionState(button, busyText, busy) {
    if (!button) return;
    button.disabled = busy;
    button.classList.toggle("is-busy", busy);
    if (busy) {
      button.dataset.readyText = button.textContent;
      button.textContent = busyText;
    } else if (button.dataset.readyText) {
      button.textContent = button.dataset.readyText;
      delete button.dataset.readyText;
    }
  }

  let progressTimer = null;
  let progressStarted = 0;

  function showProgress(label, detail) {
    const node = document.getElementById("operation-status");
    if (!node) return;
    clearInterval(progressTimer);
    progressStarted = Date.now();
    node.classList.remove("hidden");
    node.querySelector("strong").textContent = label;
    node.querySelector(".operation-copy span").textContent = detail;
    node.querySelector(".operation-time").textContent = "0s";
    node.querySelector(".operation-progress i").style.width = "8%";
    progressTimer = setInterval(() => {
      const seconds = Math.floor((Date.now() - progressStarted) / 1000);
      node.querySelector(".operation-time").textContent = `${seconds}s`;
      node.querySelector(".operation-progress i").style.width = `${Math.min(92, 8 + seconds * 5)}%`;
    }, 250);
  }

  function hideProgress() {
    clearInterval(progressTimer);
    progressTimer = null;
    document.getElementById("operation-status")?.classList.add("hidden");
  }

  function withTimeout(promise, ms) {
    return Promise.race([
      promise,
      new Promise((resolve) => setTimeout(() => resolve(null), ms)),
    ]);
  }

  async function runProbe(host, count = 3) {
    setActionState(btnQuickPing, "Testingâ€¦", true);
    showProgress("Testing connection", `${count} probes â€¢ ${host}`);
    if (netPingValEl) netPingValEl.textContent = "â€¦";
    try {
      const res = await withTimeout(sendSocketCmd(`net_ping ${host} ${count}`), 10000);
      if (res && typeof res === "string") {
        try {
          const p = JSON.parse(res);
          applyPingResult(p);
        } catch (e) {
          console.error("parse ping error:", e);
        }
      } else {
        if (netPingValEl) netPingValEl.textContent = "--";
        if (netHealthBadge) {
          netHealthBadge.textContent = "OFFLINE";
          netHealthBadge.className = "badge danger";
        }
      }
    } finally {
      setActionState(btnQuickPing, "Testingâ€¦", false);
      hideProgress();
    }
  }

  function applyPingResult(p) {
    if (netPingValEl) netPingValEl.textContent = Math.round(p.avg_ms || 0);
    if (statMin) statMin.textContent = `${(p.min_ms || 0).toFixed(1)} ms`;
    if (statAvg) statAvg.textContent = `${(p.avg_ms || 0).toFixed(1)} ms`;
    if (statMax) statMax.textContent = `${(p.max_ms || 0).toFixed(1)} ms`;
    if (statJitter) statJitter.textContent = `${(p.jitter_ms || 0).toFixed(1)} ms`;
    if (statP50) statP50.textContent = `${(p.p50_ms || 0).toFixed(1)} ms`;
    if (statP95) statP95.textContent = `${(p.p95_ms || 0).toFixed(1)} ms`;
    if (statP99) statP99.textContent = `${(p.p99_ms || 0).toFixed(1)} ms`;
    if (statLoss) statLoss.textContent = `${Math.round(p.loss_pct || 0)}%`;
    if (netLiveJitter) netLiveJitter.textContent = `Jitter: ${(p.jitter_ms || 0).toFixed(1)} ms`;

    // Health badge
    if (netHealthBadge) {
      if (p.loss_pct > 10.0) {
        netHealthBadge.textContent = "PACKET LOSS";
        netHealthBadge.className = "badge danger";
      } else if (p.jitter_ms > 20.0 || (p.spike_ms && p.spike_ms > 40.0)) {
        netHealthBadge.textContent = "JITTER SPIKE";
        netHealthBadge.className = "badge danger";
      } else if (p.avg_ms < 40.0) {
        netHealthBadge.textContent = "OPTIMAL";
        netHealthBadge.className = "badge active";
      } else {
        netHealthBadge.textContent = "STABLE";
        netHealthBadge.className = "badge";
      }
    }

    // Color code circle
    if (pingCircleEl) {
      if (p.avg_ms < 35) pingCircleEl.style.borderColor = "var(--ok)";
      else if (p.avg_ms < 75) pingCircleEl.style.borderColor = "var(--warn)";
      else pingCircleEl.style.borderColor = "var(--bad)";
    }

    if (p.samples && p.samples.length > 0) {
      p.samples.forEach((s) => {
        pingSamplesHistory.push(s);
        if (pingSamplesHistory.length > MAX_PING_SAMPLES) pingSamplesHistory.shift();
      });
      renderPingTimeline(pingSamplesHistory);
    }

    if (p.host) updateChipForHost(p.host, p.avg_ms);
  }

  function formatPingValue(v) {
    return Number.isFinite(v) && v > 0 ? `${Math.round(v)} ms` : "--";
  }

  function updateChipForHost(host, avgMs) {
    if (!host) return;
    const text = formatPingValue(avgMs);
    if (host === gatewayHost) {
      if (chipGwVal) chipGwVal.textContent = text;
    } else if (host === "1.1.1.1") {
      if (chipCfVal) chipCfVal.textContent = text;
    } else if (host === "8.8.8.8") {
      if (chipGgVal) chipGgVal.textContent = text;
    } else if (chipCustomVal) {
      chipCustomVal.textContent = text;
    }
  }

  function formatMultiSub(p) {
    if (!p || !p.host) return "";
    const parts = [];
    if (p.loss_pct != null) parts.push(`${Math.round(p.loss_pct)}% loss`);
    if (p.jitter_ms != null) parts.push(`${p.jitter_ms.toFixed(1)} jitter`);
    return parts.join(" Â· ");
  }

  function renderMultiPing(data) {
    const entries = [
      ["gateway", data.gateway],
      ["cloudflare", data.cloudflare],
      ["google", data.google],
      ["custom", data.custom],
    ];

    entries.forEach(([key, p]) => {
      const refs = mpRefs[key];
      if (!refs) return;
      if (!p || !p.host) {
        if (key === "custom") refs.host.textContent = "not set";
        refs.val.textContent = "--";
        refs.sub.textContent = "";
        return;
      }
      if (key === "gateway") gatewayHost = p.host;
      refs.host.textContent = p.host;
      refs.val.textContent = formatPingValue(p.avg_ms);
      refs.sub.textContent = formatMultiSub(p);
      updateChipForHost(p.host, p.avg_ms);
    });
  }

  async function runMultiPing() {
    if (!btnMultiPing) return;
    const customHost = customTargetInput ? customTargetInput.value.trim() : "";
    setActionState(btnMultiPing, "Testingâ€¦", true);
    showProgress("Multi-target ping", `Gateway, Cloudflare, Google${customHost ? ", " + customHost : ""}`);
    try {
      const cmd = customHost ? `net_multi_ping 3 ${customHost}` : "net_multi_ping 3";
      const res = await withTimeout(sendSocketCmd(cmd), 30000);
      if (res && typeof res === "string") {
        try {
          const data = JSON.parse(res);
          lastMultiPing = data;
          if (data.gateway && data.gateway.host) gatewayHost = data.gateway.host;
          renderMultiPing(data);

          const entry = multiEntryForRow(activeMultiKey);
          if (entry && entry.host) {
            activeTarget = entry.host;
            if (netTargetDisplay) netTargetDisplay.textContent = activeTarget;
            applyPingResult(entry);
          }
        } catch (e) {
          console.error("parse multi ping error:", e);
        }
      } else if (netHealthBadge) {
        netHealthBadge.textContent = "OFFLINE";
        netHealthBadge.className = "badge danger";
      }
    } finally {
      setActionState(btnMultiPing, "Testingâ€¦", false);
      hideProgress();
    }
  }

  function multiEntryForRow(key) {
    if (!lastMultiPing) return null;
    if (key === "gateway") return lastMultiPing.gateway;
    if (key === "cloudflare") return lastMultiPing.cloudflare;
    if (key === "google") return lastMultiPing.google;
    return lastMultiPing.custom;
  }

  multiPingRows.forEach((row) => {
    row.addEventListener("click", () => {
      const key = row.dataset.target;
      if (key === "custom") {
        const host = customTargetInput ? customTargetInput.value.trim() : "";
        if (!host) {
          customTargetBox?.classList.remove("hidden");
          customTargetInput?.focus();
          return;
        }
        activeTarget = host;
      } else if (key === "gateway") {
        activeTarget = gatewayHost;
      } else {
        activeTarget = key;
      }

      multiPingRows.forEach((r) => r.classList.toggle("active", r === row));
      activeMultiKey = key;
      const chipTarget = key === "gateway" ? "gw" : key;
      targetChips.forEach((c) => c.classList.toggle("active", c.dataset.target === chipTarget));

      if (netTargetDisplay) netTargetDisplay.textContent = activeTarget;
      const entry = multiEntryForRow(key);
      if (entry && entry.host) applyPingResult(entry);
    });
  });

  btnMultiPing?.addEventListener("click", () => {
    multiPingDone = true;
    runMultiPing();
  });

  // Pulihkan target probe kustom terakhir (tanpa menjalankan probe).
  (function restoreCustomTarget() {
    let saved = "";
    try { saved = localStorage.getItem("sg_custom_target") || ""; } catch (e) {}
    if (!saved) return;
    activeTarget = saved;
    if (customTargetInput) customTargetInput.value = saved;
    if (netTargetDisplay) netTargetDisplay.textContent = saved;
    targetChips.forEach((c) => c.classList.toggle("active", c.dataset.target === "custom"));
    if (customTargetBox) customTargetBox.classList.remove("hidden");
  })();

  // Quick Probe Button
  const btnQuickPing = document.getElementById("btn-quick-ping");
  btnQuickPing?.addEventListener("click", () => runProbe(activeTarget, 3));

  // Bufferbloat Test
  const btnRunBufferbloat = document.getElementById("btn-run-bufferbloat");
  const bbUnloadedVal = document.getElementById("bb-unloaded-val");
  const bbLoadedVal = document.getElementById("bb-loaded-val");
  const bbDeltaVal = document.getElementById("bb-delta-val");
  const bbGradeVal = document.getElementById("bb-grade-val");
  const bufferbloatBadge = document.getElementById("bufferbloat-badge");

  btnRunBufferbloat?.addEventListener("click", async () => {
    setActionState(btnRunBufferbloat, "Measuringâ€¦", true);
    showProgress("Measuring bufferbloat", "Idle latency, then loaded latency");
    if (bufferbloatBadge) {
      bufferbloatBadge.textContent = "TESTING";
      bufferbloatBadge.className = "badge danger";
    }

    try {
      const res = await withTimeout(sendSocketCmd(`net_bufferbloat ${activeTarget}`), 30000);
      if (res && typeof res === "string") {
      try {
        const bb = JSON.parse(res);
        if (bbUnloadedVal) bbUnloadedVal.textContent = `${bb.unloaded_avg_ms} ms`;
        if (bbLoadedVal) bbLoadedVal.textContent = `${bb.loaded_avg_ms} ms`;
        if (bbDeltaVal) bbDeltaVal.textContent = `+${bb.delta_ms} ms`;
        if (bbGradeVal) bbGradeVal.textContent = bb.grade;
        if (bufferbloatBadge) {
          bufferbloatBadge.textContent = bb.delta_ms < 35 ? "GRADE " + bb.grade.charAt(0) : "BUFFERBLOAT";
          bufferbloatBadge.className = bb.delta_ms < 35 ? "badge active" : "badge danger";
        }
      } catch (e) {
        console.error("parse bufferbloat error:", e);
      }
    } else {
      if (bbUnloadedVal) bbUnloadedVal.textContent = "-- ms";
      if (bbLoadedVal) bbLoadedVal.textContent = "-- ms";
      if (bbDeltaVal) bbDeltaVal.textContent = "-- ms";
      if (bbGradeVal) bbGradeVal.textContent = "--";
      if (bufferbloatBadge) {
        bufferbloatBadge.textContent = "OFFLINE";
        bufferbloatBadge.className = "badge danger";
      }
    }
    } finally {
      setActionState(btnRunBufferbloat, "Measuringâ€¦", false);
      hideProgress();
    }
  });

  // Action: Emergency Restore All
  const btnRestore = document.getElementById("btn-emergency-restore");
  btnRestore?.addEventListener("click", async () => {
    if (!confirm("Restore all GPU, CPU and network settings to stock?")) return;
    if (!confirm("This cancels every active tuning profile. Continue?")) return;
    btnRestore.disabled = true;
    btnRestore.textContent = "RESTORING...";
    const res = await sendSocketCmd("restore_all");
    btnRestore.disabled = false;
    btnRestore.textContent = "RESTORE ALL STOCK";
    showToast(cmdSucceeded(res) ? "Semua setelan dikembalikan ke stock." : "Restore gagal: " + cmdErrorMessage(res));
  });

  // Action: Session controls
  btnSessionEnd?.addEventListener("click", async () => {
    if (!confirm("End this session, wake every app and restore stock clocks?")) return;
    btnSessionEnd.disabled = true;
    btnSessionEnd.textContent = "RESTORING...";
    const res = await sendSocketCmd("session_end");
    await refreshSessionReport();
    await refreshSleepSettings();
    btnSessionEnd.textContent = "End session & restore";
    btnSessionEnd.disabled = false;
    if (!cmdSucceeded(res)) showToast("Gagal mengakhiri sesi: " + cmdErrorMessage(res));
  });

  btnSessionExport?.addEventListener("click", async () => {
    const recording = !!currentSession.recording;
    btnSessionExport.disabled = true;
    btnSessionExport.textContent = recording ? "EXPORTING..." : "STARTING...";
    const raw = await sendSocketCmd(
      recording ? "session_record stop" : "session_record start"
    );
    let msg = recording ? "Export requested." : "Recording started.";
    try {
      const j = JSON.parse(raw);
      if (j.message) msg = j.message;
      if (recording && j.stem) {
        msg += j.exported ? `\nFile: ${j.stem}` : "";
      }
    } catch (e) {}
    await refreshSessionReport();
    if (selectedGamePkg) await loadGameExports(selectedGamePkg);
    btnSessionExport.textContent = currentSession.recording
      ? "Export now"
      : "Start recording";
    btnSessionExport.disabled = false;
    alert(msg);
  });

  btnSessionWake?.addEventListener("click", async () => {
    btnSessionWake.disabled = true;
    const res = await sendSocketCmd("wake_apps");
    await refreshSleepSettings();
    await refreshSessionReport();
    btnSessionWake.disabled = false;
    if (!cmdSucceeded(res)) showToast("Wake apps gagal: " + cmdErrorMessage(res));
  });

  btnSleepToggle?.addEventListener("click", async () => {
    const next = !sleepEnabled;
    btnSleepToggle.disabled = true;
    const res = await sendSocketCmd(`set_sleep_enabled ${next ? 1 : 0}`);
    await refreshSleepSettings();
    btnSleepToggle.disabled = false;
    if (!cmdSucceeded(res)) showToast("Gagal mengubah sleep: " + cmdErrorMessage(res));
  });

  btnSleepSave?.addEventListener("click", async () => {
    const value = (sleepWhitelistInput?.value || "").trim();
    btnSleepSave.disabled = true;
    const res = await sendSocketCmd(`set_sleep_whitelist ${value}`);
    await refreshSleepSettings();
    btnSleepSave.disabled = false;
    if (!cmdSucceeded(res)) {
      showToast("Gagal menyimpan whitelist: " + cmdErrorMessage(res));
      return;
    }
    btnSleepSave.textContent = "Saved";
    setTimeout(() => (btnSleepSave.textContent = "Save whitelist"), 1200);
  });

  refreshSleepSettings();
  refreshSessionReport();
  setInterval(refreshSessionReport, 30000);
  setInterval(refreshSleepSettings, 30000);

  // Action: Samsung GOS Disable/Restore
  const btnGosDisable = document.getElementById("btn-gos-disable");
  const btnGosRestore = document.getElementById("btn-gos-restore");
  const gosStatus = document.getElementById("gos-status");
  async function refreshGosStatus() {
    const res = await sendSocketCmd("gos_status");
    if (res && typeof res === "string") {
      try {
        const j = JSON.parse(res);
        const unavailable = j.has_gos === false;
        const panel = document.getElementById("gos-title")?.closest(".panel");
        if (panel) panel.style.display = unavailable ? "none" : "";
        if (unavailable) {
          if (gosStatus) gosStatus.textContent = "Status: no GOS package on this ROM (AOSP/GSI), nothing to disable.";
        } else {
          if (gosStatus) gosStatus.textContent = "Status: " + (j.disabled ? "disabled (bypass)" : "enabled (stock)");
        }
        [btnGosDisable, btnGosRestore].forEach((btn) => {
          if (!btn) return;
          btn.disabled = unavailable;
          if (unavailable) btn.title = "Game Optimizing Service is not installed on this device";
        });
      } catch (e) {}
    }
  }
  btnGosDisable?.addEventListener("click", async () => {
    if (!confirm("Disable Samsung Game Optimizing Service?")) return;
    btnGosDisable.disabled = true;
    btnGosDisable.textContent = "DISABLING...";
    const res = await sendSocketCmd("gos_disable");
    btnGosDisable.disabled = false;
    btnGosDisable.textContent = "DISABLE GOS";
    if (!cmdSucceeded(res)) showToast("GOS gagal: " + cmdErrorMessage(res));
    refreshGosStatus();
  });
  btnGosRestore?.addEventListener("click", async () => {
    btnGosRestore.disabled = true;
    btnGosRestore.textContent = "RESTORING...";
    const res = await sendSocketCmd("gos_restore");
    btnGosRestore.disabled = false;
    btnGosRestore.textContent = "RESTORE GOS";
    if (!cmdSucceeded(res)) showToast("GOS gagal: " + cmdErrorMessage(res));
    refreshGosStatus();
  });
  refreshGosStatus();
  loadHarmony(false);
  loadHarmonyMode();
  loadHarmonySync();
  loadHarmonyRecommendations();

  // Floating HUD Controller
  function updateHudToggleState() {
    const btn = document.getElementById("btn-toggle-hud");
    const txt = document.getElementById("hud-status-text");
    if (!btn || !txt) return;

    if (window._nativeBridge && typeof window._nativeBridge.isHudRunning === "function") {
      const running = window._nativeBridge.isHudRunning();
      if (running) {
        btn.classList.remove("off");
        txt.textContent = "ON";
      } else {
        btn.classList.add("off");
        txt.textContent = "OFF";
      }
    }
  }
  window.updateHudToggleState = updateHudToggleState;

  const btnToggleHud = document.getElementById("btn-toggle-hud");
  btnToggleHud?.addEventListener("click", () => {
    if (window._nativeBridge && typeof window._nativeBridge.triggerHaptic === "function") {
      window._nativeBridge.triggerHaptic();
    }
    if (window._nativeBridge) {
      if (!window._nativeBridge.canDrawOverlays()) {
        showToast("Allow 'Display over other apps' to enable the floating HUD.");
        window._nativeBridge.requestOverlayPermission();
        return;
      }
      const running = window._nativeBridge.isHudRunning();
      window._nativeBridge.setHudEnabled(!running);
      setTimeout(updateHudToggleState, 250);
    } else {
      showToast("HUD Service only runs inside the Secreto Space app.");
    }
  });

  updateHudToggleState();

  // Auto-hide toggle (HUD pref read by OverlayService)
  function updateAutoHideToggleState() {
    const btn = document.getElementById("btn-toggle-autohide");
    const txt = document.getElementById("autohide-status-text");
    if (!btn || !txt) return;
    if (window._nativeBridge && typeof window._nativeBridge.getAutoHide === "function") {
      const on = !!window._nativeBridge.getAutoHide();
      btn.classList.toggle("off", !on);
      btn.setAttribute("aria-checked", on ? "true" : "false");
      txt.textContent = on ? "ON" : "OFF";
    }
  }
  document.getElementById("btn-toggle-autohide")?.addEventListener("click", () => {
    if (window._nativeBridge && typeof window._nativeBridge.setAutoHide === "function") {
      const next = !window._nativeBridge.getAutoHide();
      window._nativeBridge.setAutoHide(next);
      setTimeout(updateAutoHideToggleState, 250);
      showToast(next ? "Auto-hide aktif." : "Auto-hide nonaktif: HUD selalu tampil.");
    }
  });
  updateAutoHideToggleState();


  // Open app on Games tab with carousel by default
  document.querySelector('[data-tab="tab-games"]')?.click();
  // Ensure carousel mode is active on first load
  if (gamesViewMode !== "carousel") {
    setGamesViewMode("carousel");
  }
})();

