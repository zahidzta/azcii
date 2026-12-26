/* ==========================================================================
   azcii web — Interactive Terminal Controller
   - Live webcam to ASCII on HiDPI canvas
   - Exact CLI screens: CameraIdle, CameraCountdown, CameraRecording,
     ConfirmSave, FileName (no FolderSelector), Saving, Viewer
   - Full keyboard + mouse click parity
   - Zoom controls (ASCII viewport ONLY; top & bottom bars stay fixed 14px)
   - Dark / Light theme persisted in localStorage
   - Direct PC downloads: PNG, MP4 (WebCodecs H.264 + ISO BMFF muxer / MediaRecorder fallback),
     CAST (asciicast v2), TXT
   ========================================================================== */

(function () {
  "use strict";

  const Core = window.AzciiCore;
  if (!Core) {
    return;
  }

  const THEME_STORAGE_KEY = "azcii_web_theme";
  const DEFAULT_FONT_SIZE = 14;
  const MIN_FONT_SIZE = 6;
  const MAX_FONT_SIZE = 30;
  const FONT_STEP = 2;
  const TARGET_CAPTURE_INTERVAL_MS = 33; // ~30 fps
  const STATUS_TOAST_MS = 3000;
  const SPINNER_FRAMES = ["|", "/", "-", "\\"];
  const MENU_ITEMS = ["photo", "video", "open", "timer", "color", "exit"];
  const TIMER_CYCLE = [0, 3, 5, 10];

  /* ==================== DOM REFERENCES ==================== */
  const stageEl = document.getElementById("terminal-stage");
  const canvasEl = document.getElementById("ascii-canvas");
  const overlayEl = document.getElementById("stage-overlay");
  const cliBarEl = document.getElementById("cli-bar");
  const videoEl = document.getElementById("webcam-video");
  const fileInputEl = document.getElementById("open-file-input");
  const proxyInputEl = document.getElementById("filename-proxy-input");

  const btnBack = document.getElementById("btn-back");
  const btnZoomOut = document.getElementById("btn-zoom-out");
  const btnZoomReset = document.getElementById("btn-zoom-reset");
  const btnZoomIn = document.getElementById("btn-zoom-in");
  const btnTheme = document.getElementById("btn-theme");

  const canvasCtx = canvasEl.getContext("2d", { alpha: false });
  const sampleCanvas = document.createElement("canvas");
  const sampleCtx = sampleCanvas.getContext("2d", { willReadFrequently: true });
  const measureCanvas = document.createElement("canvas");
  const measureCtx = measureCanvas.getContext("2d");

  /* ==================== APPLICATION STATE ==================== */
  const state = {
    theme: document.documentElement.getAttribute("data-theme") === "light" ? "light" : "dark",
    asciiFontSize: DEFAULT_FONT_SIZE,
    cellW: 8.4,
    cellH: 16.8,
    termCols: 80,
    termRows: 24,

    screen: "CameraIdle", // CameraIdle | CameraCountdown | CameraRecording | ConfirmSave | FileName | Saving | Viewer
    selectedMenuIndex: 0,
    timerIndex: 0,
    colorEnabled: true,

    // Camera state
    mediaStream: null,
    cameraStatus: "waiting", // waiting | ready | error
    cameraError: "",
    latestGrid: null,
    lastCaptureAt: 0,

    // Status toast on CameraIdle
    statusMessage: "",
    statusExpiresAt: 0,

    // Countdown state
    countdownKind: "photo", // photo | video
    countdownEndsAt: 0,
    countdownRemaining: 0,

    // Recording state
    recorder: null,
    recCols: 0,
    recRows: 0,
    recLastLabel: "",

    // Pending capture (ConfirmSave / FileName / Saving)
    pendingCapture: null, // { kind: "photo", grid } | { kind: "video", recorder, lastGrid, durationSec }
    confirmChoice: "yes", // yes | no

    // FileName screen state (NO FolderSelector)
    nameInput: {
      value: "",
      focus: "name", // name | formats
      selectedFormatIdx: 0,
      photoFormats: { png: true, cast: true, txt: true },
      videoFormats: { mp4: true, cast: true },
      error: ""
    },

    // Saving screen state
    saving: {
      kind: "photo",
      percent: 0,
      startedAt: 0,
      timerId: null
    },

    // Viewer state (.txt or .cast)
    viewer: null, // { kind: "txt", text } | { kind: "cast", recording, screenState, nextEvent, elapsedSec, lastTickMs, userPaused, sizePaused, selectedControl }
    lastBarSignature: ""
  };

  /* ==================== THEME HELPERS ==================== */
  function getThemeColors() {
    if (state.theme === "light") {
      return {
        bgCss: "#f7f7f5",
        fgCss: "#141418",
        bgRgb: Core.LIGHT_BG_RGB,
        fgRgb: Core.LIGHT_FG_RGB
      };
    }
    return {
      bgCss: "#101014",
      fgCss: "#ebebeb",
      bgRgb: Core.DEFAULT_BG_RGB,
      fgRgb: Core.DEFAULT_FG_RGB
    };
  }

  function applyTheme(theme) {
    state.theme = theme === "light" ? "light" : "dark";
    document.documentElement.setAttribute("data-theme", state.theme);
    const metaTheme = document.querySelector('meta[name="theme-color"]');
    if (metaTheme) {
      metaTheme.setAttribute("content", state.theme === "light" ? "#f7f7f5" : "#101014");
    }
    if (btnTheme) {
      btnTheme.textContent = state.theme === "light" ? "Dark" : "Light";
      btnTheme.setAttribute(
        "aria-label",
        state.theme === "light" ? "Switch to dark theme" : "Switch to light theme"
      );
    }
    try {
      window.localStorage.setItem(THEME_STORAGE_KEY, state.theme);
    } catch (_) {
      /* Ignore storage failures on private mode or file:// */
    }
    repaintCurrentCanvas();
  }

  /* ==================== ZOOM & VIEWPORT METRICS ==================== */
  function getAsciiFontSpec(px) {
    return px + 'px "JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, Consolas, monospace';
  }

  function updateViewportMetrics() {
    const px = state.asciiFontSize;
    stageEl.style.setProperty("--ascii-font-size", px + "px");

    if (btnZoomReset) {
      const pct = Math.round((px / DEFAULT_FONT_SIZE) * 100);
      btnZoomReset.textContent = pct + "%";
    }

    measureCtx.font = getAsciiFontSpec(px);
    const measuredW = measureCtx.measureText("M").width;
    state.cellW = Math.max(3, measuredW || px * 0.6);
    state.cellH = state.cellW * 2;

    const rect = stageEl.getBoundingClientRect();
    const cssW = Math.max(1, Math.floor(rect.width));
    const cssH = Math.max(1, Math.floor(rect.height));

    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const targetW = Math.max(1, Math.round(cssW * dpr));
    const targetH = Math.max(1, Math.round(cssH * dpr));

    if (canvasEl.width !== targetW || canvasEl.height !== targetH) {
      canvasEl.width = targetW;
      canvasEl.height = targetH;
    }

    state.termCols = Math.max(1, Math.floor(cssW / state.cellW));
    state.termRows = Math.max(1, Math.floor(cssH / state.cellH));

    if (state.screen === "Viewer" && state.viewer && state.viewer.kind === "cast") {
      syncCastViewerFit();
    }

    repaintCurrentCanvas();
  }

  function setAsciiFontSize(nextPx) {
    const clamped = Math.max(MIN_FONT_SIZE, Math.min(MAX_FONT_SIZE, Math.round(nextPx)));
    if (clamped === state.asciiFontSize) {
      return;
    }
    state.asciiFontSize = clamped;
    updateViewportMetrics();
  }

  function zoomIn() {
    setAsciiFontSize(state.asciiFontSize + FONT_STEP);
  }

  function zoomOut() {
    setAsciiFontSize(state.asciiFontSize - FONT_STEP);
  }

  function zoomReset() {
    setAsciiFontSize(DEFAULT_FONT_SIZE);
  }

  /* ==================== ASCII CANVAS RENDERING ==================== */
  function clearCanvas() {
    const colors = getThemeColors();
    canvasCtx.setTransform(1, 0, 0, 1, 0, 0);
    canvasCtx.fillStyle = colors.bgCss;
    canvasCtx.fillRect(0, 0, canvasEl.width, canvasEl.height);
  }

  function renderGridToCanvas(grid) {
    const colors = getThemeColors();
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const cssW = canvasEl.width / dpr;
    const cssH = canvasEl.height / dpr;

    canvasCtx.setTransform(dpr, 0, 0, dpr, 0, 0);
    canvasCtx.fillStyle = colors.bgCss;
    canvasCtx.fillRect(0, 0, cssW, cssH);

    if (!grid || grid.width === 0 || grid.height === 0 || grid.cells.length === 0) {
      return;
    }

    const cellW = state.cellW;
    const cellH = state.cellH;
    const totalW = grid.width * cellW;
    const totalH = grid.height * cellH;
    const originX = Math.floor(Math.max(0, (cssW - totalW) / 2));
    const originY = Math.floor(Math.max(0, (cssH - totalH) / 2));

    canvasCtx.font = getAsciiFontSpec(state.asciiFontSize);
    canvasCtx.textBaseline = "middle";
    canvasCtx.textAlign = "left";

    let currentStyle = "";
    const defaultFg = colors.fgCss;

    for (let y = 0; y < grid.height; y += 1) {
      const py = originY + y * cellH + cellH * 0.5;
      if (py < -cellH || py > cssH + cellH) {
        continue;
      }
      const rowBase = y * grid.width;
      for (let x = 0; x < grid.width; x += 1) {
        const cell = grid.cells[rowBase + x];
        if (cell.ch === " ") {
          continue;
        }
        const px = originX + x * cellW;
        if (px > cssW) {
          break;
        }
        const fg = cell.fg;
        const style = fg ? "rgb(" + fg[0] + "," + fg[1] + "," + fg[2] + ")" : defaultFg;
        if (style !== currentStyle) {
          canvasCtx.fillStyle = style;
          currentStyle = style;
        }
        canvasCtx.fillText(cell.ch, px, py);
      }
    }
  }

  function repaintCurrentCanvas() {
    if (
      state.screen === "CameraIdle" ||
      state.screen === "CameraCountdown" ||
      state.screen === "CameraRecording"
    ) {
      if (state.latestGrid && state.cameraStatus === "ready") {
        renderGridToCanvas(state.latestGrid);
      } else {
        clearCanvas();
      }
    } else if (state.screen === "ConfirmSave" && state.pendingCapture) {
      const grid =
        state.pendingCapture.kind === "photo"
          ? state.pendingCapture.grid
          : state.pendingCapture.lastGrid;
      renderGridToCanvas(grid);
    } else if (state.screen === "Viewer" && state.viewer && state.viewer.kind === "cast") {
      if (!state.viewer.sizePaused) {
        renderGridToCanvas(state.viewer.screenState.grid);
      }
    }
  }

  /* ==================== CAMERA LIFECYCLE ==================== */
  function stopCamera() {
    if (state.mediaStream) {
      const tracks = state.mediaStream.getTracks();
      for (let i = 0; i < tracks.length; i += 1) {
        try {
          tracks[i].stop();
        } catch (_) {
          /* Ignore stop errors */
        }
      }
      state.mediaStream = null;
    }
    if (videoEl) {
      videoEl.srcObject = null;
    }
  }

  function describeCameraError(err) {
    if (!navigator.mediaDevices || typeof navigator.mediaDevices.getUserMedia !== "function") {
      return "Camera API unavailable (use HTTPS or localhost, or click Open to view .cast/.txt files).";
    }
    const name = err && err.name ? err.name : "";
    if (name === "NotAllowedError" || name === "PermissionDeniedError") {
      return "Camera permission denied. Allow camera access and retry, or click Open to view .cast/.txt files.";
    }
    if (name === "NotFoundError" || name === "DevicesNotFoundError") {
      return "No camera found. Connect a camera and retry, or click Open to view .cast/.txt files.";
    }
    if (name === "NotReadableError" || name === "TrackStartError") {
      return "Camera is already in use by another app.";
    }
    return "Camera unavailable" + (err && err.message ? ": " + err.message : ".");
  }

  async function startCamera() {
    stopCamera();
    state.cameraStatus = "waiting";
    state.cameraError = "";
    state.latestGrid = null;
    renderStageAndBar();

    if (!navigator.mediaDevices || typeof navigator.mediaDevices.getUserMedia !== "function") {
      state.cameraStatus = "error";
      state.cameraError = describeCameraError(null);
      renderStageAndBar();
      return;
    }

    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        video: {
          facingMode: "user",
          width: { ideal: 1280 },
          height: { ideal: 720 }
        },
        audio: false
      });
      state.mediaStream = stream;
      videoEl.srcObject = stream;
      await videoEl.play();
      state.cameraStatus = "ready";
      state.cameraError = "";
      renderStageAndBar();
    } catch (err) {
      state.cameraStatus = "error";
      state.cameraError = describeCameraError(err);
      renderStageAndBar();
    }
  }

  function captureCameraGrid(maxCols, maxRows) {
    const srcW = videoEl.videoWidth || 0;
    const srcH = videoEl.videoHeight || 0;
    if (srcW <= 0 || srcH <= 0) {
      return null;
    }
    const dims = Core.fitAsciiDimensions(srcW, srcH, maxCols, maxRows);
    if (!dims) {
      return null;
    }
    if (sampleCanvas.width !== dims.width || sampleCanvas.height !== dims.height) {
      sampleCanvas.width = dims.width;
      sampleCanvas.height = dims.height;
    }
    sampleCtx.drawImage(videoEl, 0, 0, dims.width, dims.height);
    const imgData = sampleCtx.getImageData(0, 0, dims.width, dims.height);
    return Core.rgbaToAsciiGrid(imgData.data, dims.width, dims.height, {
      colorMode: state.colorEnabled,
      mirror: true
    });
  }

  function captureCameraGridExact(width, height) {
    const srcW = videoEl.videoWidth || 0;
    const srcH = videoEl.videoHeight || 0;
    if (srcW <= 0 || srcH <= 0 || width <= 0 || height <= 0) {
      return null;
    }
    if (sampleCanvas.width !== width || sampleCanvas.height !== height) {
      sampleCanvas.width = width;
      sampleCanvas.height = height;
    }
    sampleCtx.drawImage(videoEl, 0, 0, width, height);
    const imgData = sampleCtx.getImageData(0, 0, width, height);
    return Core.rgbaToAsciiGrid(imgData.data, width, height, {
      colorMode: state.colorEnabled,
      mirror: true
    });
  }

  /* ==================== STATUS TOAST ==================== */
  function setStatusToast(message) {
    state.statusMessage = message;
    state.statusExpiresAt = performance.now() + STATUS_TOAST_MS;
    renderBottomBar();
  }

  function clearStatusToast() {
    if (state.statusMessage) {
      state.statusMessage = "";
      state.statusExpiresAt = 0;
      renderBottomBar();
    }
  }

  function hasActiveToast(now) {
    if (!state.statusMessage) {
      return false;
    }
    if (now >= state.statusExpiresAt) {
      state.statusMessage = "";
      state.statusExpiresAt = 0;
      return false;
    }
    return true;
  }

  /* ==================== SCREEN TRANSITIONS ==================== */
  function exitToLanding() {
    stopCamera();
    window.location.href = "index.html";
  }

  function enterCameraIdle(toastMessage) {
    stopSavingSpinner();
    state.screen = "CameraIdle";
    state.viewer = null;
    state.recorder = null;
    state.pendingCapture = null;
    if (proxyInputEl) {
      proxyInputEl.blur();
    }
    if (toastMessage) {
      setStatusToast(toastMessage);
    }
    renderStageAndBar();
  }

  function triggerPhotoCaptureNow() {
    if (!state.latestGrid || state.cameraStatus !== "ready") {
      setStatusToast("Waiting for camera...");
      return;
    }
    state.pendingCapture = {
      kind: "photo",
      grid: Core.cloneGrid(state.latestGrid)
    };
    state.confirmChoice = "yes";
    state.screen = "ConfirmSave";
    renderStageAndBar();
  }

  function startVideoRecordingNow() {
    if (!state.latestGrid || state.cameraStatus !== "ready") {
      setStatusToast("Waiting for camera...");
      return;
    }
    const grid = Core.cloneGrid(state.latestGrid);
    state.recCols = grid.width;
    state.recRows = grid.height;
    state.recorder = new Core.CastRecorder(grid.width, grid.height);
    state.recorder.addFrame(grid, 0.0);
    state.recLastLabel = "";
    state.screen = "CameraRecording";
    renderStageAndBar();
  }

  function stopVideoRecording() {
    if (state.screen !== "CameraRecording" || !state.recorder) {
      return;
    }
    const recorder = state.recorder;
    const durationSec = recorder.getElapsedSec();
    const frames = recorder.getFrames();
    const lastGrid =
      frames.length > 0
        ? Core.cloneGrid(frames[frames.length - 1].grid)
        : Core.cloneGrid(state.latestGrid);

    state.recorder = null;
    state.pendingCapture = {
      kind: "video",
      recorder: recorder,
      lastGrid: lastGrid,
      durationSec: durationSec
    };
    state.confirmChoice = "yes";
    state.screen = "ConfirmSave";
    renderStageAndBar();
  }

  function startCaptureAction(kind) {
    if (!state.latestGrid || state.cameraStatus !== "ready") {
      setStatusToast("Waiting for camera...");
      return;
    }
    const delaySec = TIMER_CYCLE[state.timerIndex];
    if (delaySec === 0) {
      if (kind === "photo") {
        triggerPhotoCaptureNow();
      } else {
        startVideoRecordingNow();
      }
      return;
    }
    state.countdownKind = kind;
    state.countdownEndsAt = performance.now() + delaySec * 1000;
    state.countdownRemaining = delaySec;
    state.screen = "CameraCountdown";
    renderStageAndBar();
  }

  function activateIdleMenuItem(index) {
    clearStatusToast();
    state.selectedMenuIndex = index;
    const item = MENU_ITEMS[index];
    if (item === "photo") {
      startCaptureAction("photo");
    } else if (item === "video") {
      startCaptureAction("video");
    } else if (item === "open") {
      openFilePicker();
    } else if (item === "timer") {
      state.timerIndex = (state.timerIndex + 1) % TIMER_CYCLE.length;
      renderBottomBar();
    } else if (item === "color") {
      state.colorEnabled = !state.colorEnabled;
      renderBottomBar();
    } else if (item === "exit") {
      exitToLanding();
    }
  }

  function enterFileNameScreen() {
    if (!state.pendingCapture) {
      enterCameraIdle();
      return;
    }
    state.screen = "FileName";
    state.nameInput.value = "";
    state.nameInput.focus = "name";
    state.nameInput.selectedFormatIdx = 0;
    state.nameInput.photoFormats = { png: true, cast: true, txt: true };
    state.nameInput.videoFormats = { mp4: true, cast: true };
    state.nameInput.error = "";
    if (proxyInputEl) {
      proxyInputEl.value = "";
    }
    renderStageAndBar();
    focusProxyInputIfNeeded();
  }

  function focusProxyInputIfNeeded() {
    if (state.screen === "FileName" && state.nameInput.focus === "name" && proxyInputEl) {
      proxyInputEl.value = state.nameInput.value;
      try {
        proxyInputEl.focus({ preventScroll: true });
      } catch (_) {
        proxyInputEl.focus();
      }
    } else if (proxyInputEl && document.activeElement === proxyInputEl) {
      proxyInputEl.blur();
    }
  }

  function getActiveFormatList() {
    if (state.pendingCapture && state.pendingCapture.kind === "video") {
      return [
        { key: "mp4", label: "mp4", checked: state.nameInput.videoFormats.mp4 },
        { key: "cast", label: "cast", checked: state.nameInput.videoFormats.cast }
      ];
    }
    return [
      { key: "png", label: "png", checked: state.nameInput.photoFormats.png },
      { key: "cast", label: "cast", checked: state.nameInput.photoFormats.cast },
      { key: "txt", label: "txt", checked: state.nameInput.photoFormats.txt }
    ];
  }

  function toggleFormatAtIndex(idx) {
    const isVideo = state.pendingCapture && state.pendingCapture.kind === "video";
    if (isVideo) {
      const keys = ["mp4", "cast"];
      const key = keys[idx];
      if (key) {
        state.nameInput.videoFormats[key] = !state.nameInput.videoFormats[key];
      }
    } else {
      const keys = ["png", "cast", "txt"];
      const key = keys[idx];
      if (key) {
        state.nameInput.photoFormats[key] = !state.nameInput.photoFormats[key];
      }
    }
    state.nameInput.error = "";
    renderStageAndBar();
  }

  function anyFormatSelected() {
    const list = getActiveFormatList();
    for (let i = 0; i < list.length; i += 1) {
      if (list[i].checked) {
        return true;
      }
    }
    return false;
  }

  function submitSaveFromFileName() {
    const validation = Core.validateFileName(state.nameInput.value);
    if (!validation.ok) {
      state.nameInput.error = validation.error;
      state.nameInput.focus = "name";
      renderStageAndBar();
      focusProxyInputIfNeeded();
      return;
    }
    if (!anyFormatSelected()) {
      state.nameInput.error = "Select at least one format.";
      state.nameInput.focus = "formats";
      renderStageAndBar();
      return;
    }
    state.nameInput.error = "";
    runSaveFlow(validation.name);
  }

  /* ==================== SAVING & PC DOWNLOADS ==================== */
  function stopSavingSpinner() {
    if (state.saving.timerId !== null) {
      window.clearInterval(state.saving.timerId);
      state.saving.timerId = null;
    }
  }

  function updateSavingView() {
    if (state.screen !== "Saving") {
      return;
    }
    const elapsedMs = Math.max(0, performance.now() - state.saving.startedAt);
    const spin = SPINNER_FRAMES[Math.floor(elapsedMs / 120) % SPINNER_FRAMES.length];
    const kindLabel = state.saving.kind === "video" ? "Saving video..." : "Saving photo...";
    const heading = "[" + spin + "] " + kindLabel + " Please wait.";
    const bar = Core.formatProgressBar(state.saving.percent, 28);

    const headEl = overlayEl.querySelector("[data-saving-heading]");
    const barEl = overlayEl.querySelector("[data-saving-bar]");
    if (headEl && barEl) {
      headEl.textContent = heading;
      barEl.textContent = bar;
    }
  }

  function setSavingPercent(pct) {
    state.saving.percent = Math.max(0, Math.min(100, Math.round(pct)));
    updateSavingView();
  }

  function sleepMs(ms) {
    return new Promise(function (resolve) {
      window.setTimeout(resolve, ms);
    });
  }

  function triggerBlobDownload(blob, fileName) {
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = fileName;
    a.style.display = "none";
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    window.setTimeout(function () {
      URL.revokeObjectURL(url);
    }, 10000);
  }

  async function downloadFilesSequentially(files) {
    for (let i = 0; i < files.length; i += 1) {
      triggerBlobDownload(files[i].blob, files[i].name);
      if (i + 1 < files.length) {
        await sleepMs(180);
      }
    }
  }

  function rasterizeGridToPngBlob(grid) {
    return new Promise(function (resolve, reject) {
      const colors = getThemeColors();
      const raster = Core.rasterizeGridToRgba(grid, {
        bgRgb: colors.bgRgb,
        defaultFgRgb: colors.fgRgb
      });
      const off = document.createElement("canvas");
      off.width = raster.width;
      off.height = raster.height;
      const ctx = off.getContext("2d");
      if (!ctx) {
        reject(new Error("Could not initialize PNG canvas context."));
        return;
      }
      const imgData = new ImageData(raster.data, raster.width, raster.height);
      ctx.putImageData(imgData, 0, 0);
      off.toBlob(function (blob) {
        if (!blob) {
          reject(new Error("Failed to encode PNG blob."));
          return;
        }
        resolve(blob);
      }, "image/png");
    });
  }

  function computeFrameDurationsMs(frames, totalDurationSec) {
    const durations = new Array(frames.length);
    for (let i = 0; i < frames.length; i += 1) {
      if (i + 1 < frames.length) {
        const delta = Math.round((frames[i + 1].time - frames[i].time) * 1000);
        durations[i] = Math.max(16, delta);
      } else {
        const tail = Math.round((totalDurationSec - frames[i].time) * 1000);
        durations[i] = Math.max(33, Math.min(1000, tail > 0 ? tail : 33));
      }
    }
    return durations;
  }

  async function findSupportedAvcConfig(width, height) {
    if (typeof window.VideoEncoder !== "function" || typeof window.VideoFrame !== "function") {
      return null;
    }
    const codecs = ["avc1.640028", "avc1.4d0028", "avc1.42e01f", "avc1.42001f"];
    for (let i = 0; i < codecs.length; i += 1) {
      const cfg = {
        codec: codecs[i],
        width: width,
        height: height,
        bitrate: 4000000,
        framerate: 30,
        avc: { format: "avc" }
      };
      try {
        const support = await window.VideoEncoder.isConfigSupported(cfg);
        if (support && support.supported) {
          return cfg;
        }
      } catch (_) {
        /* Try next profile */
      }
    }
    return null;
  }

  function extractAvcCAndSampleBytes(chunkBytes, currentAvcC) {
    // If we already have a valid avcC, assume AVCC length-prefixed format.
    if (currentAvcC) {
      return { avcC: currentAvcC, data: chunkBytes };
    }
    // Check if chunkBytes is unexpectedly Annex-B (starts with 0x00 0x00 0x00 0x01 or 0x00 0x00 0x01)
    const isAnnexB =
      (chunkBytes.length >= 4 &&
        chunkBytes[0] === 0 &&
        chunkBytes[1] === 0 &&
        chunkBytes[2] === 0 &&
        chunkBytes[3] === 1) ||
      (chunkBytes.length >= 3 &&
        chunkBytes[0] === 0 &&
        chunkBytes[1] === 0 &&
        chunkBytes[2] === 1);
    if (!isAnnexB) {
      return { avcC: null, data: chunkBytes };
    }
    const nals = Core.splitAnnexBNals(chunkBytes);
    let sps = null;
    let pps = null;
    const bodyParts = [];
    for (let i = 0; i < nals.length; i += 1) {
      const nal = nals[i];
      const nalType = nal[0] & 0x1f;
      if (nalType === 7 && !sps) {
        sps = nal;
      } else if (nalType === 8 && !pps) {
        pps = nal;
      } else {
        const lenBuf = new Uint8Array(4);
        const len = nal.byteLength;
        lenBuf[0] = (len >>> 24) & 0xff;
        lenBuf[1] = (len >>> 16) & 0xff;
        lenBuf[2] = (len >>> 8) & 0xff;
        lenBuf[3] = len & 0xff;
        bodyParts.push(lenBuf, nal);
      }
    }
    let totalLen = 0;
    for (let i = 0; i < bodyParts.length; i += 1) {
      totalLen += bodyParts[i].byteLength;
    }
    const merged = new Uint8Array(totalLen);
    let offset = 0;
    for (let i = 0; i < bodyParts.length; i += 1) {
      merged.set(bodyParts[i], offset);
      offset += bodyParts[i].byteLength;
    }
    const builtAvcC = sps && pps ? Core.buildAvcCFromSpsPps(sps, pps) : null;
    return { avcC: builtAvcC, data: merged };
  }

  async function encodeVideoWithWebCodecs(frames, durationsMs, onProgress) {
    const firstGrid = frames[0].grid;
    const rawW = firstGrid.width * Core.CELL_PX_WIDTH;
    const rawH = firstGrid.height * Core.CELL_PX_HEIGHT;
    const target = Core.mp4TargetDimensions(rawW, rawH);

    const encConfig = await findSupportedAvcConfig(target.width, target.height);
    if (!encConfig) {
      return null;
    }

    const colors = getThemeColors();
    const rawCanvas = document.createElement("canvas");
    rawCanvas.width = rawW;
    rawCanvas.height = rawH;
    const rawCtx = rawCanvas.getContext("2d");

    const needsScale = target.width !== rawW || target.height !== rawH;
    const encCanvas = needsScale ? document.createElement("canvas") : rawCanvas;
    if (needsScale) {
      encCanvas.width = target.width;
      encCanvas.height = target.height;
    }
    const encCtx = encCanvas.getContext("2d");

    let avcC = null;
    let encodeError = null;
    const encodedChunks = [];

    const encoder = new window.VideoEncoder({
      output: function (chunk, metadata) {
        const bytes = new Uint8Array(chunk.byteLength);
        chunk.copyTo(bytes);

        if (!avcC && metadata && metadata.decoderConfig && metadata.decoderConfig.description) {
          const desc = metadata.decoderConfig.description;
          avcC =
            desc instanceof Uint8Array
              ? new Uint8Array(desc)
              : new Uint8Array(desc instanceof ArrayBuffer ? desc : desc.buffer);
        }

        const extracted = extractAvcCAndSampleBytes(bytes, avcC);
        if (!avcC && extracted.avcC) {
          avcC = extracted.avcC;
        }

        encodedChunks.push({
          data: extracted.data,
          isKey: chunk.type === "key",
          timestampUs: chunk.timestamp
        });
      },
      error: function (err) {
        encodeError = err;
      }
    });

    encoder.configure(encConfig);

    let cursorUs = 0;
    for (let i = 0; i < frames.length; i += 1) {
      if (encodeError) {
        break;
      }
      const raster = Core.rasterizeGridToRgba(frames[i].grid, {
        bgRgb: colors.bgRgb,
        defaultFgRgb: colors.fgRgb
      });
      const imgData = new ImageData(raster.data, raster.width, raster.height);
      rawCtx.putImageData(imgData, 0, 0);

      if (needsScale) {
        encCtx.imageSmoothingEnabled = true;
        encCtx.imageSmoothingQuality = "high";
        encCtx.drawImage(rawCanvas, 0, 0, rawW, rawH, 0, 0, target.width, target.height);
      }

      const durUs = durationsMs[i] * 1000;
      const vf = new window.VideoFrame(encCanvas, {
        timestamp: cursorUs,
        duration: durUs
      });
      try {
        encoder.encode(vf, { keyFrame: i === 0 || i % 60 === 0 });
      } finally {
        vf.close();
      }
      cursorUs += durUs;

      onProgress((i + 1) / (frames.length + 1));

      if (i % 4 === 0) {
        await sleepMs(0);
      }
    }

    await encoder.flush();
    encoder.close();

    if (encodeError) {
      throw encodeError;
    }
    if (!avcC || encodedChunks.length === 0) {
      return null;
    }

    const samples = new Array(encodedChunks.length);
    for (let i = 0; i < encodedChunks.length; i += 1) {
      samples[i] = {
        data: encodedChunks[i].data,
        durationMs: durationsMs[i] || 33,
        isKey: encodedChunks[i].isKey
      };
    }

    const mp4Bytes = Core.muxAvcToMp4({
      width: target.width,
      height: target.height,
      avcC: avcC,
      samples: samples,
      timescale: 1000
    });
    onProgress(1);

    return {
      blob: new Blob([mp4Bytes], { type: "video/mp4" }),
      ext: ".mp4"
    };
  }

  async function encodeVideoWithMediaRecorder(frames, durationsMs, onProgress) {
    if (typeof window.MediaRecorder !== "function") {
      throw new Error("Video encoding is not supported in this browser.");
    }
    const firstGrid = frames[0].grid;
    const rawW = firstGrid.width * Core.CELL_PX_WIDTH;
    const rawH = firstGrid.height * Core.CELL_PX_HEIGHT;
    const target = Core.mp4TargetDimensions(rawW, rawH);

    const colors = getThemeColors();
    const rawCanvas = document.createElement("canvas");
    rawCanvas.width = rawW;
    rawCanvas.height = rawH;
    const rawCtx = rawCanvas.getContext("2d");

    const needsScale = target.width !== rawW || target.height !== rawH;
    const encCanvas = needsScale ? document.createElement("canvas") : rawCanvas;
    if (needsScale) {
      encCanvas.width = target.width;
      encCanvas.height = target.height;
    }
    const encCtx = encCanvas.getContext("2d");

    const mimeCandidates = [
      { mime: "video/mp4", ext: ".mp4" },
      { mime: "video/webm;codecs=vp9", ext: ".webm" },
      { mime: "video/webm;codecs=vp8", ext: ".webm" },
      { mime: "video/webm", ext: ".webm" }
    ];
    let chosen = { mime: "", ext: ".webm" };
    for (let i = 0; i < mimeCandidates.length; i += 1) {
      if (
        typeof window.MediaRecorder.isTypeSupported === "function" &&
        window.MediaRecorder.isTypeSupported(mimeCandidates[i].mime)
      ) {
        chosen = mimeCandidates[i];
        break;
      }
    }

    const stream = encCanvas.captureStream(30);
    const chunks = [];
    const options = chosen.mime
      ? { mimeType: chosen.mime, videoBitsPerSecond: 4000000 }
      : { videoBitsPerSecond: 4000000 };
    const recorder = new window.MediaRecorder(stream, options);

    const stoppedPromise = new Promise(function (resolve, reject) {
      recorder.ondataavailable = function (ev) {
        if (ev.data && ev.data.size > 0) {
          chunks.push(ev.data);
        }
      };
      recorder.onerror = function (ev) {
        reject(ev.error || new Error("MediaRecorder encoding failed."));
      };
      recorder.onstop = function () {
        resolve();
      };
    });

    recorder.start();
    for (let i = 0; i < frames.length; i += 1) {
      const raster = Core.rasterizeGridToRgba(frames[i].grid, {
        bgRgb: colors.bgRgb,
        defaultFgRgb: colors.fgRgb
      });
      const imgData = new ImageData(raster.data, raster.width, raster.height);
      rawCtx.putImageData(imgData, 0, 0);
      if (needsScale) {
        encCtx.drawImage(rawCanvas, 0, 0, rawW, rawH, 0, 0, target.width, target.height);
      }
      onProgress((i + 1) / frames.length);
      await sleepMs(Math.max(16, Math.min(1000, durationsMs[i] || 33)));
    }
    recorder.stop();
    await stoppedPromise;

    const blobType = chosen.mime || "video/webm";
    return {
      blob: new Blob(chunks, { type: blobType }),
      ext: chosen.ext
    };
  }

  async function runSaveFlow(stem) {
    const pending = state.pendingCapture;
    if (!pending) {
      enterCameraIdle();
      return;
    }

    state.screen = "Saving";
    state.saving.kind = pending.kind;
    state.saving.percent = 0;
    state.saving.startedAt = performance.now();
    renderStageAndBar();

    stopSavingSpinner();
    state.saving.timerId = window.setInterval(updateSavingView, 120);

    try {
      const downloads = [];
      const savedExts = [];

      if (pending.kind === "photo") {
        const fmts = state.nameInput.photoFormats;
        const totalSteps = (fmts.png ? 1 : 0) + (fmts.cast ? 1 : 0) + (fmts.txt ? 1 : 0);
        let done = 0;

        if (fmts.png) {
          const pngBlob = await rasterizeGridToPngBlob(pending.grid);
          downloads.push({ name: stem + ".png", blob: pngBlob });
          savedExts.push(".png");
          done += 1;
          setSavingPercent((done / totalSteps) * 100);
          await sleepMs(0);
        }

        if (fmts.cast) {
          const castText = Core.formatPhotoCast(pending.grid);
          downloads.push({
            name: stem + ".cast",
            blob: new Blob([castText], { type: "text/plain;charset=utf-8" })
          });
          savedExts.push(".cast");
          done += 1;
          setSavingPercent((done / totalSteps) * 100);
        }

        if (fmts.txt) {
          const txtText = Core.formatPlainText(pending.grid);
          downloads.push({
            name: stem + ".txt",
            blob: new Blob([txtText], { type: "text/plain;charset=utf-8" })
          });
          savedExts.push(".txt");
          done += 1;
          setSavingPercent((done / totalSteps) * 100);
        }
      } else {
        const fmts = state.nameInput.videoFormats;
        const frames = pending.recorder.getFrames();
        if (!frames.length) {
          throw new Error("Cannot export an empty recording.");
        }

        if (fmts.mp4) {
          const durationsMs = computeFrameDurationsMs(frames, pending.durationSec);
          const mp4Weight = fmts.cast ? 90 : 100;
          let result = null;
          try {
            result = await encodeVideoWithWebCodecs(frames, durationsMs, function (ratio) {
              setSavingPercent(ratio * mp4Weight);
            });
          } catch (_) {
            result = null;
          }
          if (!result) {
            result = await encodeVideoWithMediaRecorder(frames, durationsMs, function (ratio) {
              setSavingPercent(ratio * mp4Weight);
            });
          }
          downloads.push({ name: stem + result.ext, blob: result.blob });
          savedExts.push(result.ext);
        }

        if (fmts.cast) {
          const castText = pending.recorder.toCastString();
          downloads.push({
            name: stem + ".cast",
            blob: new Blob([castText], { type: "text/plain;charset=utf-8" })
          });
          savedExts.push(".cast");
          setSavingPercent(100);
        }
      }

      setSavingPercent(100);
      await downloadFilesSequentially(downloads);
      stopSavingSpinner();
      enterCameraIdle(Core.formatSavedSummary(stem, savedExts));
    } catch (err) {
      stopSavingSpinner();
      state.screen = "FileName";
      state.nameInput.error =
        "Save failed: " + (err && err.message ? err.message : "Unexpected error.");
      renderStageAndBar();
    }
  }

  /* ==================== OPEN & VIEWER (.cast / .txt) ==================== */
  function openFilePicker() {
    if (!fileInputEl) {
      return;
    }
    fileInputEl.value = "";
    fileInputEl.click();
  }

  function createCastViewer(recording) {
    const screenState = Core.createScreenState(recording.header.width, recording.header.height);
    const viewer = {
      kind: "cast",
      recording: recording,
      screenState: screenState,
      nextEvent: 0,
      elapsedSec: 0,
      lastTickMs: performance.now(),
      userPaused: false,
      sizePaused: false,
      selectedControl: "playPause" // playPause | back
    };
    applyCastEventsUpToElapsed(viewer);
    if (isCastFinished(viewer)) {
      viewer.lastTickMs = null;
    }
    return viewer;
  }

  function isCastVideo(viewer) {
    return viewer.recording.events.length > 1;
  }

  function isCastFinished(viewer) {
    return viewer.nextEvent >= viewer.recording.events.length;
  }

  function isCastPaused(viewer) {
    return viewer.userPaused || viewer.sizePaused;
  }

  function isCastPlaying(viewer) {
    return !isCastPaused(viewer) && !isCastFinished(viewer);
  }

  function castTotalDurationSec(viewer) {
    const evs = viewer.recording.events;
    if (!evs.length) {
      return 0;
    }
    return Math.max(0, evs[evs.length - 1].time);
  }

  function applyCastEventsUpToElapsed(viewer) {
    const evs = viewer.recording.events;
    let applied = false;
    while (viewer.nextEvent < evs.length && evs[viewer.nextEvent].time <= viewer.elapsedSec) {
      Core.applyAnsiOutput(viewer.screenState, evs[viewer.nextEvent].data);
      viewer.nextEvent += 1;
      applied = true;
    }
    return applied;
  }

  function restartCastViewer(viewer) {
    viewer.screenState = Core.createScreenState(
      viewer.recording.header.width,
      viewer.recording.header.height
    );
    viewer.nextEvent = 0;
    viewer.elapsedSec = 0;
    viewer.userPaused = false;
    viewer.lastTickMs = viewer.sizePaused ? null : performance.now();
    applyCastEventsUpToElapsed(viewer);
    if (isCastFinished(viewer)) {
      viewer.lastTickMs = null;
    }
    if (!viewer.sizePaused) {
      renderGridToCanvas(viewer.screenState.grid);
    }
    renderBottomBar();
  }

  function toggleCastPause(viewer) {
    if (!isCastVideo(viewer)) {
      return;
    }
    if (isCastFinished(viewer)) {
      restartCastViewer(viewer);
      return;
    }
    viewer.userPaused = !viewer.userPaused;
    viewer.lastTickMs = isCastPaused(viewer) ? null : performance.now();
    renderBottomBar();
  }

  function syncCastViewerFit() {
    if (!state.viewer || state.viewer.kind !== "cast") {
      return;
    }
    const viewer = state.viewer;
    const reqW = viewer.recording.header.width;
    const reqH = viewer.recording.header.height;
    const tooSmall = state.termCols < reqW || state.termRows < reqH;

    if (tooSmall) {
      viewer.sizePaused = true;
      viewer.lastTickMs = null;
    } else if (viewer.sizePaused) {
      viewer.sizePaused = false;
      if (!viewer.userPaused && !isCastFinished(viewer)) {
        viewer.lastTickMs = performance.now();
      }
    }
    renderStageAndBar();
  }

  function advanceCastViewer(now) {
    const viewer = state.viewer;
    if (!viewer || viewer.kind !== "cast") {
      return;
    }
    if (isCastPaused(viewer) || isCastFinished(viewer)) {
      viewer.lastTickMs = null;
      return;
    }
    if (viewer.lastTickMs !== null) {
      const deltaSec = Math.max(0, (now - viewer.lastTickMs) / 1000);
      viewer.elapsedSec += deltaSec;
    }
    viewer.lastTickMs = now;

    const changed = applyCastEventsUpToElapsed(viewer);
    if (isCastFinished(viewer)) {
      viewer.lastTickMs = null;
    }
    if (changed && !viewer.sizePaused) {
      renderGridToCanvas(viewer.screenState.grid);
    }

    const sig =
      (isCastPlaying(viewer) ? "1" : "0") +
      "|" +
      viewer.selectedControl +
      "|" +
      Core.formatElapsed(viewer.elapsedSec) +
      "|" +
      Core.formatElapsed(castTotalDurationSec(viewer));
    if (sig !== state.lastBarSignature) {
      state.lastBarSignature = sig;
      renderBottomBar();
    }
  }

  async function openLocalFile(file) {
    if (!file) {
      return;
    }
    const lowerName = String(file.name || "").toLowerCase();
    if (!lowerName.endsWith(".cast") && !lowerName.endsWith(".txt")) {
      setStatusToast("Only .cast and .txt files can be opened.");
      return;
    }
    try {
      const text = await file.text();
      if (lowerName.endsWith(".txt")) {
        state.viewer = { kind: "txt", text: text };
        state.screen = "Viewer";
        renderStageAndBar();
      } else {
        const recording = Core.parseCast(text);
        state.viewer = createCastViewer(recording);
        state.screen = "Viewer";
        syncCastViewerFit();
      }
    } catch (err) {
      setStatusToast(
        "Failed to open file: " + (err && err.message ? err.message : "Invalid file.")
      );
    }
  }

  /* ==================== STAGE & BOTTOM BAR RENDERING ==================== */
  function createCliButton(text, className, onClick) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = className || "cli-item";
    btn.textContent = text;
    btn.addEventListener("click", onClick);
    return btn;
  }

  function renderStageOverlay() {
    overlayEl.innerHTML = "";

    if (
      state.screen === "CameraIdle" ||
      state.screen === "CameraCountdown" ||
      state.screen === "CameraRecording"
    ) {
      if (state.cameraStatus === "ready" && state.latestGrid) {
        canvasEl.hidden = false;
        overlayEl.hidden = true;
        return;
      }

      canvasEl.hidden = true;
      overlayEl.hidden = false;

      if (state.cameraStatus === "error") {
        const p = document.createElement("p");
        p.className = "cli-message";
        p.textContent = state.cameraError;
        overlayEl.appendChild(p);

        const retryBtn = document.createElement("button");
        retryBtn.type = "button";
        retryBtn.className = "cli-inline-btn";
        retryBtn.textContent = "[Retry camera]";
        retryBtn.addEventListener("click", function () {
          startCamera();
        });
        overlayEl.appendChild(retryBtn);
      } else {
        const p = document.createElement("p");
        p.className = "cli-message";
        p.textContent = "Waiting for camera...";
        overlayEl.appendChild(p);
      }
      return;
    }

    if (state.screen === "ConfirmSave") {
      canvasEl.hidden = false;
      overlayEl.hidden = true;
      repaintCurrentCanvas();
      return;
    }

    if (state.screen === "FileName") {
      canvasEl.hidden = true;
      overlayEl.hidden = false;

      const wrap = document.createElement("div");
      wrap.className = "filename-screen";

      // Row 1: File name (NO "Save in:" line, NO FolderSelector)
      const nameFocused = state.nameInput.focus === "name";
      const nameRow = document.createElement("div");
      nameRow.className = "cli-row";

      const nameBtn = document.createElement("button");
      nameBtn.type = "button";
      nameBtn.className = "cli-name-trigger";
      nameBtn.addEventListener("click", function () {
        state.nameInput.focus = "name";
        renderStageAndBar();
        focusProxyInputIfNeeded();
      });

      const prefixSpan = document.createElement("span");
      prefixSpan.textContent = (nameFocused ? "> " : "  ") + "File name: " + state.nameInput.value;
      nameBtn.appendChild(prefixSpan);

      if (nameFocused) {
        const cursorSpan = document.createElement("span");
        cursorSpan.className = "cli-cursor";
        cursorSpan.textContent = "_";
        nameBtn.appendChild(cursorSpan);
      }
      nameRow.appendChild(nameBtn);
      wrap.appendChild(nameRow);

      // Spacer
      const spacer1 = document.createElement("div");
      spacer1.className = "cli-row-spacer";
      wrap.appendChild(spacer1);

      // Row 2: Formats
      const fmtFocused = state.nameInput.focus === "formats";
      const fmtRow = document.createElement("div");
      fmtRow.className = "cli-row";

      const fmtLead = document.createElement("span");
      fmtLead.textContent = (fmtFocused ? "> " : "  ") + "Formats:  ";
      fmtRow.appendChild(fmtLead);

      const list = getActiveFormatList();
      for (let i = 0; i < list.length; i += 1) {
        const item = list[i];
        const marker = fmtFocused && i === state.nameInput.selectedFormatIdx ? "> " : "  ";
        const check = item.checked ? "x" : " ";
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "cli-format-btn";
        btn.textContent = marker + "[" + check + "] " + item.label + (i + 1 < list.length ? "  " : "");
        (function (idx) {
          btn.addEventListener("click", function () {
            state.nameInput.focus = "formats";
            state.nameInput.selectedFormatIdx = idx;
            toggleFormatAtIndex(idx);
            if (proxyInputEl) {
              proxyInputEl.blur();
            }
          });
        })(i);
        fmtRow.appendChild(btn);
      }
      wrap.appendChild(fmtRow);

      // Spacer + optional error
      if (state.nameInput.error) {
        const spacer2 = document.createElement("div");
        spacer2.className = "cli-row-spacer";
        wrap.appendChild(spacer2);

        const errRow = document.createElement("div");
        errRow.className = "cli-row cli-error-line";
        errRow.textContent = state.nameInput.error;
        wrap.appendChild(errRow);
      }

      overlayEl.appendChild(wrap);
      return;
    }

    if (state.screen === "Saving") {
      canvasEl.hidden = true;
      overlayEl.hidden = false;

      const wrap = document.createElement("div");
      wrap.className = "saving-screen";

      const head = document.createElement("div");
      head.className = "cli-row";
      head.setAttribute("data-saving-heading", "");
      wrap.appendChild(head);

      const spacer = document.createElement("div");
      spacer.className = "cli-row-spacer";
      wrap.appendChild(spacer);

      const bar = document.createElement("div");
      bar.className = "cli-row";
      bar.setAttribute("data-saving-bar", "");
      wrap.appendChild(bar);

      overlayEl.appendChild(wrap);
      updateSavingView();
      return;
    }

    if (state.screen === "Viewer" && state.viewer) {
      if (state.viewer.kind === "txt") {
        canvasEl.hidden = true;
        overlayEl.hidden = false;
        const pre = document.createElement("pre");
        pre.className = "txt-viewer";
        pre.textContent = state.viewer.text;
        overlayEl.appendChild(pre);
        return;
      }

      if (state.viewer.kind === "cast") {
        if (state.viewer.sizePaused) {
          canvasEl.hidden = true;
          overlayEl.hidden = false;
          const reqW = state.viewer.recording.header.width;
          const reqH = state.viewer.recording.header.height;
          const p = document.createElement("p");
          p.className = "cli-message";
          p.textContent =
            "This file needs " +
            reqW +
            "x" +
            reqH +
            ". Your terminal is " +
            state.termCols +
            "x" +
            state.termRows +
            ".";
          overlayEl.appendChild(p);
        } else {
          canvasEl.hidden = false;
          overlayEl.hidden = true;
          renderGridToCanvas(state.viewer.screenState.grid);
        }
        return;
      }
    }
  }

  function renderBottomBar() {
    cliBarEl.innerHTML = "";

    if (state.screen === "CameraIdle") {
      if (hasActiveToast(performance.now())) {
        const span = document.createElement("span");
        span.className = "cli-static";
        span.textContent = state.statusMessage;
        span.addEventListener("click", clearStatusToast);
        cliBarEl.appendChild(span);
        return;
      }

      const timerSec = TIMER_CYCLE[state.timerIndex];
      const labels = [
        "Photo",
        "Video",
        "Open",
        "Timer: " + timerSec + "s",
        state.colorEnabled ? "Color: ON" : "Color: OFF",
        "Exit (x)"
      ];

      for (let i = 0; i < labels.length; i += 1) {
        const prefix = i === state.selectedMenuIndex ? "> " : "  ";
        (function (idx) {
          const btn = createCliButton(prefix + labels[idx], "cli-item", function () {
            activateIdleMenuItem(idx);
          });
          cliBarEl.appendChild(btn);
        })(i);
      }
      return;
    }

    if (state.screen === "CameraCountdown") {
      const label = state.countdownKind === "video" ? "Video" : "Photo";
      const textSpan = document.createElement("span");
      textSpan.className = "cli-static cli-static-gap";
      textSpan.textContent = label + " in " + state.countdownRemaining + "...";
      cliBarEl.appendChild(textSpan);

      const cancelBtn = createCliButton("Cancel (x)", "cli-item", function () {
        enterCameraIdle();
      });
      cliBarEl.appendChild(cancelBtn);
      return;
    }

    if (state.screen === "CameraRecording") {
      const elapsedSec = state.recorder ? state.recorder.getElapsedSec() : 0;
      const dot = document.createElement("span");
      dot.className = "cli-static rec-dot-cli";
      dot.textContent = "●";
      cliBarEl.appendChild(dot);

      const recText = document.createElement("span");
      recText.className = "cli-static cli-static-gap";
      recText.textContent = " REC " + Core.formatElapsed(elapsedSec);
      cliBarEl.appendChild(recText);

      const stopBtn = createCliButton("> Stop", "cli-item", function () {
        stopVideoRecording();
      });
      cliBarEl.appendChild(stopBtn);
      return;
    }

    if (state.screen === "ConfirmSave") {
      const kind = state.pendingCapture && state.pendingCapture.kind === "video" ? "video" : "photo";
      const qSpan = document.createElement("span");
      qSpan.className = "cli-static cli-static-gap";
      qSpan.textContent = "Do you want to save this " + kind + "?";
      cliBarEl.appendChild(qSpan);

      const yesPrefix = state.confirmChoice === "yes" ? "> " : "  ";
      const noPrefix = state.confirmChoice === "no" ? "> " : "  ";

      const yesBtn = createCliButton(yesPrefix + "Yes", "cli-item", function () {
        state.confirmChoice = "yes";
        enterFileNameScreen();
      });
      const noBtn = createCliButton(noPrefix + "No", "cli-item", function () {
        state.confirmChoice = "no";
        enterCameraIdle();
      });

      cliBarEl.appendChild(yesBtn);
      cliBarEl.appendChild(noBtn);
      return;
    }

    if (state.screen === "FileName") {
      const hintSpan = document.createElement("span");
      hintSpan.className = "cli-static";
      hintSpan.textContent = "[^/v] Switch  [</>] Format  [Space] Toggle  ";
      cliBarEl.appendChild(hintSpan);

      const saveBtn = createCliButton("[Enter] Save", "cli-item cli-item-tight", function () {
        submitSaveFromFileName();
      });
      cliBarEl.appendChild(saveBtn);

      const sep = document.createElement("span");
      sep.className = "cli-static";
      sep.textContent = " ";
      cliBarEl.appendChild(sep);

      const backBtn = createCliButton("[Esc] Back", "cli-item cli-item-tight", function () {
        state.screen = "ConfirmSave";
        if (proxyInputEl) {
          proxyInputEl.blur();
        }
        renderStageAndBar();
      });
      cliBarEl.appendChild(backBtn);
      return;
    }

    if (state.screen === "Saving") {
      return;
    }

    if (state.screen === "Viewer" && state.viewer) {
      const viewer = state.viewer;
      const showVideoControls =
        viewer.kind === "cast" && !viewer.sizePaused && isCastVideo(viewer);

      if (!showVideoControls) {
        const backBtn = createCliButton("Back (x)", "cli-item", function () {
          enterCameraIdle();
        });
        cliBarEl.appendChild(backBtn);
        return;
      }

      const playLabel = isCastPlaying(viewer) ? "Pause" : "Play ";
      const playPrefix = viewer.selectedControl === "playPause" ? "> " : "  ";
      const backPrefix = viewer.selectedControl === "back" ? "> " : "  ";

      const playBtn = createCliButton(playPrefix + playLabel, "cli-item", function () {
        viewer.selectedControl = "playPause";
        toggleCastPause(viewer);
      });
      const backBtn = createCliButton(backPrefix + "Back (x)", "cli-item", function () {
        viewer.selectedControl = "back";
        enterCameraIdle();
      });
      const timeSpan = document.createElement("span");
      timeSpan.className = "cli-static";
      timeSpan.textContent =
        "  " +
        Core.formatElapsed(viewer.elapsedSec) +
        " / " +
        Core.formatElapsed(castTotalDurationSec(viewer));

      cliBarEl.appendChild(playBtn);
      cliBarEl.appendChild(backBtn);
      cliBarEl.appendChild(timeSpan);
    }
  }

  function renderStageAndBar() {
    renderStageOverlay();
    renderBottomBar();
  }

  /* ==================== MAIN ANIMATION LOOP ==================== */
  function animationTick(now) {
    if (state.screen === "CameraIdle") {
      if (state.statusMessage && now >= state.statusExpiresAt) {
        state.statusMessage = "";
        state.statusExpiresAt = 0;
        renderBottomBar();
      }
      if (state.cameraStatus === "ready" && now - state.lastCaptureAt >= TARGET_CAPTURE_INTERVAL_MS) {
        state.lastCaptureAt = now;
        const grid = captureCameraGrid(state.termCols, state.termRows);
        if (grid) {
          const wasEmpty = !state.latestGrid;
          state.latestGrid = grid;
          if (wasEmpty) {
            renderStageOverlay();
          }
          renderGridToCanvas(grid);
        }
      }
    } else if (state.screen === "CameraCountdown") {
      if (state.cameraStatus === "ready" && now - state.lastCaptureAt >= TARGET_CAPTURE_INTERVAL_MS) {
        state.lastCaptureAt = now;
        const grid = captureCameraGrid(state.termCols, state.termRows);
        if (grid) {
          state.latestGrid = grid;
          renderGridToCanvas(grid);
        }
      }
      const remainingMs = state.countdownEndsAt - now;
      if (remainingMs <= 0) {
        if (state.countdownKind === "photo") {
          triggerPhotoCaptureNow();
        } else {
          startVideoRecordingNow();
        }
      } else {
        const nextRemaining = Math.ceil(remainingMs / 1000);
        if (nextRemaining !== state.countdownRemaining) {
          state.countdownRemaining = nextRemaining;
          renderBottomBar();
        }
      }
    } else if (state.screen === "CameraRecording") {
      if (
        state.cameraStatus === "ready" &&
        state.recorder &&
        now - state.lastCaptureAt >= TARGET_CAPTURE_INTERVAL_MS
      ) {
        state.lastCaptureAt = now;
        const grid = captureCameraGridExact(state.recCols, state.recRows);
        if (grid) {
          state.latestGrid = grid;
          state.recorder.addFrame(grid);
          renderGridToCanvas(grid);
        }
      }
      if (state.recorder) {
        const elapsedLabel = Core.formatElapsed(state.recorder.getElapsedSec());
        if (elapsedLabel !== state.recLastLabel) {
          state.recLastLabel = elapsedLabel;
          renderBottomBar();
        }
      }
    } else if (state.screen === "Viewer" && state.viewer && state.viewer.kind === "cast") {
      advanceCastViewer(now);
    }

    window.requestAnimationFrame(animationTick);
  }

  /* ==================== KEYBOARD HANDLING ==================== */
  function isZoomShortcut(e) {
    if (!(e.ctrlKey || e.metaKey)) {
      return false;
    }
    if (e.key === "+" || e.key === "=" || e.code === "Equal" || e.code === "NumpadAdd") {
      e.preventDefault();
      zoomIn();
      return true;
    }
    if (e.key === "-" || e.key === "_" || e.code === "Minus" || e.code === "NumpadSubtract") {
      e.preventDefault();
      zoomOut();
      return true;
    }
    if (e.key === "0" || e.code === "Digit0" || e.code === "Numpad0") {
      e.preventDefault();
      zoomReset();
      return true;
    }
    return false;
  }

  function handleKeyDown(e) {
    // 1. Intercept zoom shortcuts BEFORE browser zooms the page
    if (isZoomShortcut(e)) {
      return;
    }

    // 2. Global Ctrl+C exits like CLI
    if (e.ctrlKey && !e.metaKey && !e.altKey && (e.key === "c" || e.key === "C")) {
      if (state.screen !== "FileName") {
        e.preventDefault();
        exitToLanding();
        return;
      }
    }

    // 3. Per-screen keyboard handlers
    if (state.screen === "CameraIdle") {
      if (hasActiveToast(performance.now())) {
        clearStatusToast();
      }
      if (e.key === "ArrowLeft") {
        e.preventDefault();
        state.selectedMenuIndex =
          (state.selectedMenuIndex - 1 + MENU_ITEMS.length) % MENU_ITEMS.length;
        renderBottomBar();
      } else if (e.key === "ArrowRight") {
        e.preventDefault();
        state.selectedMenuIndex = (state.selectedMenuIndex + 1) % MENU_ITEMS.length;
        renderBottomBar();
      } else if (e.key === "Enter") {
        e.preventDefault();
        activateIdleMenuItem(state.selectedMenuIndex);
      } else if (e.key === "x" || e.key === "X") {
        e.preventDefault();
        exitToLanding();
      }
      return;
    }

    if (state.screen === "CameraCountdown") {
      if (e.key === "x" || e.key === "X" || e.key === "Escape") {
        e.preventDefault();
        enterCameraIdle();
      }
      return;
    }

    if (state.screen === "CameraRecording") {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        stopVideoRecording();
      }
      return;
    }

    if (state.screen === "ConfirmSave") {
      if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
        e.preventDefault();
        state.confirmChoice = state.confirmChoice === "yes" ? "no" : "yes";
        renderBottomBar();
      } else if (e.key === "Enter") {
        e.preventDefault();
        if (state.confirmChoice === "yes") {
          enterFileNameScreen();
        } else {
          enterCameraIdle();
        }
      } else if (e.key === "y" || e.key === "Y") {
        e.preventDefault();
        state.confirmChoice = "yes";
        enterFileNameScreen();
      } else if (e.key === "n" || e.key === "N" || e.key === "x" || e.key === "X" || e.key === "Escape") {
        e.preventDefault();
        enterCameraIdle();
      }
      return;
    }

    if (state.screen === "FileName") {
      if (e.key === "Escape") {
        e.preventDefault();
        state.screen = "ConfirmSave";
        if (proxyInputEl) {
          proxyInputEl.blur();
        }
        renderStageAndBar();
        return;
      }
      if (e.key === "ArrowUp" || e.key === "ArrowDown" || e.key === "Tab") {
        e.preventDefault();
        state.nameInput.focus = state.nameInput.focus === "name" ? "formats" : "name";
        renderStageAndBar();
        focusProxyInputIfNeeded();
        return;
      }
      if (e.key === "Enter") {
        e.preventDefault();
        submitSaveFromFileName();
        return;
      }

      if (state.nameInput.focus === "formats") {
        const count = getActiveFormatList().length;
        if (e.key === "ArrowLeft") {
          e.preventDefault();
          state.nameInput.selectedFormatIdx =
            (state.nameInput.selectedFormatIdx - 1 + count) % count;
          renderStageAndBar();
        } else if (e.key === "ArrowRight") {
          e.preventDefault();
          state.nameInput.selectedFormatIdx = (state.nameInput.selectedFormatIdx + 1) % count;
          renderStageAndBar();
        } else if (e.key === " ") {
          e.preventDefault();
          toggleFormatAtIndex(state.nameInput.selectedFormatIdx);
        }
        return;
      }

      // Focus is "name": ensure proxy input receives regular typing
      if (document.activeElement !== proxyInputEl) {
        if (e.key === "Backspace") {
          e.preventDefault();
          state.nameInput.value = state.nameInput.value.slice(0, -1);
          state.nameInput.error = "";
          if (proxyInputEl) {
            proxyInputEl.value = state.nameInput.value;
          }
          renderStageAndBar();
        } else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
          e.preventDefault();
          state.nameInput.value += e.key;
          state.nameInput.error = "";
          if (proxyInputEl) {
            proxyInputEl.value = state.nameInput.value;
          }
          renderStageAndBar();
        }
      }
      return;
    }

    if (state.screen === "Viewer" && state.viewer) {
      const viewer = state.viewer;
      const hasVideoControls =
        viewer.kind === "cast" && !viewer.sizePaused && isCastVideo(viewer);

      if (e.key === "x" || e.key === "X" || e.key === "Escape") {
        e.preventDefault();
        enterCameraIdle();
        return;
      }
      if (hasVideoControls) {
        if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
          e.preventDefault();
          viewer.selectedControl =
            viewer.selectedControl === "playPause" ? "back" : "playPause";
          renderBottomBar();
        } else if (e.key === " ") {
          e.preventDefault();
          viewer.selectedControl = "playPause";
          toggleCastPause(viewer);
        } else if (e.key === "Enter") {
          e.preventDefault();
          if (viewer.selectedControl === "playPause") {
            toggleCastPause(viewer);
          } else {
            enterCameraIdle();
          }
        }
      }
    }
  }

  /* ==================== EVENT WIRING ==================== */
  function wireEvents() {
    if (btnBack) {
      btnBack.addEventListener("click", function () {
        stopCamera();
      });
    }

    if (btnZoomOut) {
      btnZoomOut.addEventListener("click", zoomOut);
    }
    if (btnZoomReset) {
      btnZoomReset.addEventListener("click", zoomReset);
    }
    if (btnZoomIn) {
      btnZoomIn.addEventListener("click", zoomIn);
    }
    if (btnTheme) {
      btnTheme.addEventListener("click", function () {
        applyTheme(state.theme === "dark" ? "light" : "dark");
      });
    }

    if (fileInputEl) {
      fileInputEl.addEventListener("change", function () {
        const file = fileInputEl.files && fileInputEl.files[0];
        if (file) {
          openLocalFile(file);
        }
      });
    }

    if (proxyInputEl) {
      proxyInputEl.addEventListener("input", function () {
        if (state.screen !== "FileName") {
          return;
        }
        state.nameInput.value = proxyInputEl.value.replace(/[\r\n\t]/g, "");
        state.nameInput.error = "";
        renderStageOverlay();
      });
    }

    // Intercept Ctrl+Wheel browser zoom -> zoom ASCII viewport only
    window.addEventListener(
      "wheel",
      function (e) {
        if (e.ctrlKey || e.metaKey) {
          e.preventDefault();
          if (e.deltaY < 0) {
            zoomIn();
          } else if (e.deltaY > 0) {
            zoomOut();
          }
        }
      },
      { passive: false }
    );

    window.addEventListener("keydown", handleKeyDown, true);

    // Drag-and-drop .cast / .txt files anywhere
    let dragDepth = 0;
    window.addEventListener("dragenter", function (e) {
      e.preventDefault();
      dragDepth += 1;
      stageEl.classList.add("is-drag-over");
    });
    window.addEventListener("dragover", function (e) {
      e.preventDefault();
    });
    window.addEventListener("dragleave", function (e) {
      e.preventDefault();
      dragDepth = Math.max(0, dragDepth - 1);
      if (dragDepth === 0) {
        stageEl.classList.remove("is-drag-over");
      }
    });
    window.addEventListener("drop", function (e) {
      e.preventDefault();
      dragDepth = 0;
      stageEl.classList.remove("is-drag-over");
      const files = e.dataTransfer && e.dataTransfer.files;
      if (files && files.length > 0 && state.screen !== "Saving") {
        openLocalFile(files[0]);
      }
    });

    // Resize handling
    window.addEventListener("resize", updateViewportMetrics);
    if (typeof window.ResizeObserver === "function") {
      const ro = new window.ResizeObserver(function () {
        updateViewportMetrics();
      });
      ro.observe(stageEl);
    }

    // Re-measure once webfont finishes loading so cellW is exact
    if (document.fonts && document.fonts.ready) {
      document.fonts.ready.then(function () {
        updateViewportMetrics();
      });
    }

    // Cleanup camera stream on navigation / close
    window.addEventListener("pagehide", stopCamera);
    window.addEventListener("beforeunload", stopCamera);
  }

  /* ==================== BOOTSTRAP ==================== */
  function init() {
    applyTheme(state.theme);
    wireEvents();
    updateViewportMetrics();
    renderStageAndBar();
    startCamera();
    window.requestAnimationFrame(animationTick);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
