/* ==========================================================================
   azcii web — Core Engine (Zero-dependency, Browser + Node.js compatible)
   Faithful port of src/ascii.rs, src/cast.rs, src/media.rs, src/storage.rs
   ========================================================================== */

(function (globalScope) {
  "use strict";

  const ASCII_RAMP = " .:-=+*#%@";
  const CELL_PX_WIDTH = 8;
  const CELL_PX_HEIGHT = 16;
  const MAX_MP4_LONG_EDGE = 1920;
  const MAX_MP4_SHORT_EDGE = 1080;

  const DEFAULT_BG_RGB = [16, 16, 20];
  const DEFAULT_FG_RGB = [235, 235, 235];
  const LIGHT_BG_RGB = [247, 247, 245];
  const LIGHT_FG_RGB = [20, 20, 24];

  const BRIGHTNESS_LUT = new Array(256);
  for (let b = 0; b < 256; b += 1) {
    const idx = Math.floor((b * (ASCII_RAMP.length - 1) + 127) / 255);
    BRIGHTNESS_LUT[b] = ASCII_RAMP[idx];
  }

  const GLYPHS_8X16 = {
    " ": [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    ".": [
      0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
      0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00
    ],
    ":": [
      0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00,
      0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00, 0x00
    ],
    "-": [
      0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7e,
      0x7e, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00
    ],
    "=": [
      0x00, 0x00, 0x00, 0x00, 0x00, 0x7e, 0x7e, 0x00,
      0x00, 0x7e, 0x7e, 0x00, 0x00, 0x00, 0x00, 0x00
    ],
    "+": [
      0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x18, 0x7e,
      0x7e, 0x18, 0x18, 0x18, 0x00, 0x00, 0x00, 0x00
    ],
    "*": [
      0x00, 0x00, 0x00, 0x18, 0x5a, 0x3c, 0xff, 0x3c,
      0x5a, 0x18, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00
    ],
    "#": [
      0x00, 0x00, 0x24, 0x24, 0x24, 0x7e, 0x7e, 0x24,
      0x24, 0x7e, 0x7e, 0x24, 0x24, 0x00, 0x00, 0x00
    ],
    "%": [
      0x00, 0x00, 0x62, 0x94, 0x68, 0x08, 0x10, 0x10,
      0x20, 0x2c, 0x52, 0x8c, 0x00, 0x00, 0x00, 0x00
    ],
    "@": [
      0x00, 0x00, 0x3c, 0x42, 0x99, 0xa5, 0xad, 0xad,
      0xaf, 0x90, 0x42, 0x3c, 0x00, 0x00, 0x00, 0x00
    ]
  };

  const FALLBACK_GLYPH_8X16 = [
    0x00, 0x00, 0x3c, 0x3c, 0x3c, 0x3c, 0x3c, 0x3c,
    0x3c, 0x3c, 0x3c, 0x3c, 0x00, 0x00, 0x00, 0x00
  ];

  const ANSI16_TABLE = [
    [0, 0, 0],
    [205, 49, 49],
    [13, 188, 121],
    [229, 229, 16],
    [36, 114, 200],
    [188, 63, 188],
    [17, 168, 205],
    [229, 229, 229],
    [102, 102, 102],
    [241, 76, 76],
    [35, 209, 139],
    [245, 245, 67],
    [59, 142, 234],
    [214, 112, 214],
    [41, 184, 219],
    [255, 255, 255]
  ];

  const ANSI_CUBE = [0, 95, 135, 175, 215, 255];

  /* ==================== ASCII CONVERSION ==================== */

  function brightnessToChar(brightness) {
    const b = Math.max(0, Math.min(255, brightness | 0));
    return BRIGHTNESS_LUT[b];
  }

  function rgbLuminance(r, g, b) {
    return ((54 * (r & 0xff) + 183 * (g & 0xff) + 19 * (b & 0xff) + 128) >> 8) & 0xff;
  }

  function fitAsciiDimensions(srcW, srcH, maxW, maxH) {
    if (srcW <= 0 || srcH <= 0 || maxW <= 0 || maxH <= 0) {
      return null;
    }
    const maxWi = Math.floor(maxW);
    const maxHi = Math.floor(maxH);
    if (maxWi <= 0 || maxHi <= 0) {
      return null;
    }

    const heightForMaxW = (maxWi * srcH) / (srcW * 2.0);
    if (heightForMaxW <= maxHi) {
      const targetH = Math.max(1, Math.min(maxHi, Math.round(heightForMaxW)));
      return { width: maxWi, height: targetH };
    }
    const widthForMaxH = (maxHi * 2.0 * srcW) / srcH;
    const targetW = Math.max(1, Math.min(maxWi, Math.round(widthForMaxH)));
    return { width: targetW, height: maxHi };
  }

  function createFilledGrid(width, height) {
    const w = Math.max(0, width | 0);
    const h = Math.max(0, height | 0);
    const len = w * h;
    const cells = new Array(len);
    for (let i = 0; i < len; i += 1) {
      cells[i] = { ch: " ", fg: null };
    }
    return { width: w, height: h, cells: cells };
  }

  function cloneGrid(grid) {
    if (!grid) {
      return createFilledGrid(0, 0);
    }
    const len = grid.cells.length;
    const cells = new Array(len);
    for (let i = 0; i < len; i += 1) {
      const c = grid.cells[i];
      cells[i] = {
        ch: c.ch,
        fg: c.fg ? [c.fg[0], c.fg[1], c.fg[2]] : null
      };
    }
    return { width: grid.width, height: grid.height, cells: cells };
  }

  function rgbaToAsciiGrid(rgba, width, height, options) {
    const opts = options || {};
    const colorMode = opts.colorMode !== false;
    const mirror = opts.mirror !== false;
    const w = Math.max(0, width | 0);
    const h = Math.max(0, height | 0);
    const cells = new Array(w * h);

    for (let y = 0; y < h; y += 1) {
      const rowBase = y * w;
      for (let x = 0; x < w; x += 1) {
        const srcX = mirror ? w - 1 - x : x;
        const pIdx = (rowBase + srcX) * 4;
        const r = rgba[pIdx] & 0xff;
        const g = rgba[pIdx + 1] & 0xff;
        const b = rgba[pIdx + 2] & 0xff;
        const ch = BRIGHTNESS_LUT[rgbLuminance(r, g, b)];
        cells[rowBase + x] = {
          ch: ch,
          fg: colorMode ? [r, g, b] : null
        };
      }
    }

    return { width: w, height: h, cells: cells };
  }

  /* ==================== FILENAME VALIDATION ==================== */

  function isValidFileNameChar(ch) {
    if (!ch || ch.length === 0) {
      return false;
    }
    const code = ch.charCodeAt(0);
    if (code < 32 || code === 127) {
      return false;
    }
    return "/\\<>:\"|?*".indexOf(ch) === -1;
  }

  function validateFileName(raw) {
    const trimmed = String(raw == null ? "" : raw).trim();
    if (trimmed.length === 0) {
      return { ok: false, error: "File name cannot be empty." };
    }
    if (trimmed === "." || trimmed === "..") {
      return { ok: false, error: "Invalid file name." };
    }
    for (let i = 0; i < trimmed.length; i += 1) {
      if (!isValidFileNameChar(trimmed[i])) {
        return { ok: false, error: "File name contains invalid characters." };
      }
    }
    return { ok: true, name: trimmed };
  }

  /* ==================== ASCIICAST V2 & ANSI ENGINE ==================== */

  function fgEqual(a, b) {
    if (a === b) {
      return true;
    }
    if (!a || !b) {
      return false;
    }
    return a[0] === b[0] && a[1] === b[1] && a[2] === b[2];
  }

  function formatPlainText(grid) {
    if (!grid || grid.width === 0 || grid.height === 0 || grid.cells.length === 0) {
      return "";
    }
    const rows = new Array(grid.height);
    for (let y = 0; y < grid.height; y += 1) {
      let line = "";
      const base = y * grid.width;
      for (let x = 0; x < grid.width; x += 1) {
        line += grid.cells[base + x].ch;
      }
      rows[y] = line;
    }
    return rows.join("\n");
  }

  function formatGridAnsi(grid) {
    let out = "\x1b[H";
    let lastFg = null;

    for (let y = 0; y < grid.height; y += 1) {
      if (y > 0) {
        out += "\r\n";
      }
      const base = y * grid.width;
      for (let x = 0; x < grid.width; x += 1) {
        const cell = grid.cells[base + x];
        const fg = cell.fg || null;
        if (!fgEqual(lastFg, fg)) {
          if (fg === null) {
            out += "\x1b[0m";
          } else {
            out += "\x1b[38;2;" + fg[0] + ";" + fg[1] + ";" + fg[2] + "m";
          }
          lastFg = fg;
        }
        out += cell.ch;
      }
    }

    if (lastFg !== null) {
      out += "\x1b[0m";
    }
    return out;
  }

  function formatGridDiff(prev, next) {
    if (!prev || prev.width !== next.width || prev.height !== next.height || prev.cells.length === 0) {
      return formatGridAnsi(next);
    }

    let out = "";
    let cursorX = -1;
    let cursorY = -1;
    let lastFg = null;

    for (let y = 0; y < next.height; y += 1) {
      const base = y * next.width;
      for (let x = 0; x < next.width; x += 1) {
        const prevCell = prev.cells[base + x];
        const nextCell = next.cells[base + x];
        const prevFg = prevCell.fg || null;
        const nextFg = nextCell.fg || null;

        if (prevCell.ch === nextCell.ch && fgEqual(prevFg, nextFg)) {
          continue;
        }

        if (cursorX !== x || cursorY !== y) {
          out += "\x1b[" + (y + 1) + ";" + (x + 1) + "H";
        }
        if (!fgEqual(lastFg, nextFg)) {
          if (nextFg === null) {
            out += "\x1b[0m";
          } else {
            out += "\x1b[38;2;" + nextFg[0] + ";" + nextFg[1] + ";" + nextFg[2] + "m";
          }
          lastFg = nextFg;
        }
        out += nextCell.ch;
        cursorX = x + 1;
        cursorY = y;
      }
    }

    if (lastFg !== null) {
      out += "\x1b[0m";
    }
    return out;
  }

  function formatCastHeaderLine(width, height, timestampSec) {
    const ts =
      typeof timestampSec === "number" && Number.isFinite(timestampSec)
        ? Math.floor(timestampSec)
        : Math.floor(Date.now() / 1000);
    return JSON.stringify({
      version: 2,
      width: width,
      height: height,
      timestamp: ts,
      env: { TERM: "xterm-256color" }
    });
  }

  function formatCastEventLine(timeSec, data) {
    const rounded = Math.round(Math.max(0, timeSec) * 1000) / 1000;
    const timeStr = rounded === 0 ? "0.0" : String(rounded);
    return "[" + timeStr + ",\"o\"," + JSON.stringify(data) + "]";
  }

  function formatPhotoCast(grid, timestampSec) {
    const header = formatCastHeaderLine(grid.width, grid.height, timestampSec);
    const ansiFrame = formatGridAnsi(grid);
    return header + "\n" + formatCastEventLine(0.0, ansiFrame) + "\n";
  }

  class CastRecorder {
    constructor(width, height, options) {
      const opts = options || {};
      this.width = width | 0;
      this.height = height | 0;
      this.nowFn = typeof opts.nowFn === "function" ? opts.nowFn : function () {
        return Date.now();
      };
      this.timestamp =
        typeof opts.timestampSec === "number"
          ? Math.floor(opts.timestampSec)
          : Math.floor(Date.now() / 1000);
      this.startedAt = this.nowFn();
      this.events = [];
      this.frames = [];
      this.prevGrid = null;
      this.lastTimeSec = 0;
    }

    getDimensions() {
      return { width: this.width, height: this.height };
    }

    getElapsedSec() {
      return Math.max(0, (this.nowFn() - this.startedAt) / 1000);
    }

    addFrame(grid, elapsedSecOverride) {
      if (!grid || grid.width !== this.width || grid.height !== this.height) {
        return false;
      }

      if (this.prevGrid === null) {
        const full = formatGridAnsi(grid);
        const snapshot = cloneGrid(grid);
        this.events.push({ time: 0.0, data: full });
        this.frames.push({ time: 0.0, grid: snapshot });
        this.prevGrid = cloneGrid(grid);
        this.lastTimeSec = 0.0;
        return true;
      }

      const diff = formatGridDiff(this.prevGrid, grid);
      if (diff.length === 0) {
        return false;
      }

      const rawSec =
        typeof elapsedSecOverride === "number" && Number.isFinite(elapsedSecOverride)
          ? elapsedSecOverride
          : this.getElapsedSec();
      const rounded = Math.round(Math.max(this.lastTimeSec, rawSec) * 1000) / 1000;
      this.lastTimeSec = rounded;

      const snapshot = cloneGrid(grid);
      this.events.push({ time: rounded, data: diff });
      this.frames.push({ time: rounded, grid: snapshot });
      this.prevGrid = cloneGrid(grid);
      return true;
    }

    getEvents() {
      return this.events;
    }

    getFrames() {
      return this.frames;
    }

    toCastString() {
      const lines = [formatCastHeaderLine(this.width, this.height, this.timestamp)];
      for (let i = 0; i < this.events.length; i += 1) {
        lines.push(formatCastEventLine(this.events[i].time, this.events[i].data));
      }
      return lines.join("\n") + "\n";
    }
  }

  function parseCast(text) {
    const rawLines = String(text == null ? "" : text).split(/\r?\n/);
    let header = null;
    const events = [];

    for (let i = 0; i < rawLines.length; i += 1) {
      const trimmed = rawLines[i].trim();
      if (trimmed.length === 0) {
        continue;
      }

      if (header === null) {
        let parsed;
        try {
          parsed = JSON.parse(trimmed);
        } catch (err) {
          throw new Error("Invalid asciicast header: " + err.message);
        }
        if (
          !parsed ||
          typeof parsed !== "object" ||
          parsed.version !== 2 ||
          typeof parsed.width !== "number" ||
          typeof parsed.height !== "number" ||
          parsed.width <= 0 ||
          parsed.height <= 0
        ) {
          throw new Error("Unsupported asciicast header");
        }
        header = {
          version: 2,
          width: Math.floor(parsed.width),
          height: Math.floor(parsed.height),
          timestamp: typeof parsed.timestamp === "number" ? parsed.timestamp : 0,
          env: parsed.env || null
        };
        continue;
      }

      let ev;
      try {
        ev = JSON.parse(trimmed);
      } catch (err) {
        throw new Error("Invalid asciicast event: " + err.message);
      }
      if (!Array.isArray(ev) || ev.length < 3) {
        throw new Error("Invalid asciicast event");
      }
      const time = ev[0];
      const eventType = ev[1];
      const data = ev[2];
      if (typeof time !== "number" || !Number.isFinite(time) || time < 0) {
        throw new Error("Invalid asciicast timestamp");
      }
      if (typeof eventType !== "string" || typeof data !== "string") {
        throw new Error("Invalid asciicast event payload");
      }
      if (eventType === "o") {
        events.push({ time: time, data: data });
      }
    }

    if (header === null) {
      throw new Error("Empty asciicast file");
    }

    return { header: header, events: events };
  }

  function ansi256ToRgb(idx) {
    const n = Math.max(0, Math.min(255, idx | 0));
    if (n < 16) {
      const c = ANSI16_TABLE[n];
      return [c[0], c[1], c[2]];
    }
    if (n <= 231) {
      const offset = n - 16;
      const r = ANSI_CUBE[Math.floor(offset / 36)];
      const g = ANSI_CUBE[Math.floor((offset % 36) / 6)];
      const b = ANSI_CUBE[offset % 6];
      return [r, g, b];
    }
    const gray = 8 + 10 * (n - 232);
    return [gray, gray, gray];
  }

  function createScreenState(width, height) {
    return {
      grid: createFilledGrid(width, height),
      cursorX: 0,
      cursorY: 0,
      fg: null
    };
  }

  function applyCursorPosition(params, screenState) {
    const parts = params.split(";");
    const rawRow = parts[0] ? parseInt(parts[0], 10) : 1;
    const rawCol = parts[1] ? parseInt(parts[1], 10) : 1;
    const row = Number.isFinite(rawRow) && rawRow > 0 ? rawRow : 1;
    const col = Number.isFinite(rawCol) && rawCol > 0 ? rawCol : 1;

    const maxX = Math.max(0, screenState.grid.width - 1);
    const maxY = Math.max(0, screenState.grid.height - 1);
    screenState.cursorX = Math.max(0, Math.min(maxX, col - 1));
    screenState.cursorY = Math.max(0, Math.min(maxY, row - 1));
  }

  function applySgrParams(params, screenState) {
    if (params.length === 0) {
      screenState.fg = null;
      return;
    }

    const parts = params.split(";");
    const codes = new Array(parts.length);
    for (let i = 0; i < parts.length; i += 1) {
      if (parts[i].length === 0) {
        codes[i] = 0;
      } else {
        const parsed = parseInt(parts[i], 10);
        codes[i] = Number.isFinite(parsed) && parsed >= 0 ? parsed : 0;
      }
    }

    let i = 0;
    while (i < codes.length) {
      const code = codes[i];
      if (code === 0 || code === 39) {
        screenState.fg = null;
        i += 1;
      } else if (code === 38) {
        if (codes[i + 1] === 2 && i + 4 < codes.length) {
          const r = Math.min(255, codes[i + 2]);
          const g = Math.min(255, codes[i + 3]);
          const b = Math.min(255, codes[i + 4]);
          screenState.fg = [r, g, b];
          i += 5;
        } else if (codes[i + 1] === 5 && i + 2 < codes.length) {
          const idx = Math.min(255, codes[i + 2]);
          screenState.fg = ansi256ToRgb(idx);
          i += 3;
        } else {
          i += 1;
        }
      } else if (code >= 30 && code <= 37) {
        screenState.fg = ansi256ToRgb(code - 30);
        i += 1;
      } else if (code >= 90 && code <= 97) {
        screenState.fg = ansi256ToRgb(code - 90 + 8);
        i += 1;
      } else {
        i += 1;
      }
    }
  }

  function applyAnsiOutput(screenState, data) {
    const grid = screenState.grid;
    let idx = 0;
    const len = data.length;

    while (idx < len) {
      const code = data.charCodeAt(idx);
      if (code === 0x1b) {
        if (idx + 1 < len && data.charCodeAt(idx + 1) === 0x5b) {
          let scan = idx + 2;
          while (scan < len) {
            const c = data.charCodeAt(scan);
            if (c >= 0x20 && c <= 0x3f) {
              scan += 1;
            } else {
              break;
            }
          }
          if (scan < len) {
            const finalByte = data.charCodeAt(scan);
            if (finalByte >= 0x40 && finalByte <= 0x7e) {
              const params = data.slice(idx + 2, scan);
              if (finalByte === 0x48 || finalByte === 0x66) {
                applyCursorPosition(params, screenState);
              } else if (finalByte === 0x6d) {
                applySgrParams(params, screenState);
              } else if (finalByte === 0x4a && (params === "2" || params === "3")) {
                for (let k = 0; k < grid.cells.length; k += 1) {
                  grid.cells[k] = { ch: " ", fg: null };
                }
              }
              idx = scan + 1;
              continue;
            }
          }
        }
        idx += 1;
        continue;
      }

      const ch = data[idx];
      idx += 1;

      if (ch === "\r") {
        screenState.cursorX = 0;
      } else if (ch === "\n") {
        screenState.cursorY = Math.min(screenState.cursorY + 1, Math.max(0, grid.height - 1));
      } else if (code >= 32 && code !== 127) {
        if (screenState.cursorX < grid.width && screenState.cursorY < grid.height) {
          const cellIdx = screenState.cursorY * grid.width + screenState.cursorX;
          grid.cells[cellIdx] = {
            ch: ch,
            fg: screenState.fg ? [screenState.fg[0], screenState.fg[1], screenState.fg[2]] : null
          };
          screenState.cursorX += 1;
        }
      }
    }
  }

  /* ==================== 8x16 RASTERIZER & MP4 DIMENSIONS ==================== */

  function getGlyph8x16(ch) {
    return Object.prototype.hasOwnProperty.call(GLYPHS_8X16, ch)
      ? GLYPHS_8X16[ch]
      : FALLBACK_GLYPH_8X16;
  }

  function rasterizeGridToRgba(grid, options) {
    const opts = options || {};
    const bg = opts.bgRgb || DEFAULT_BG_RGB;
    const defaultFg = opts.defaultFgRgb || DEFAULT_FG_RGB;

    const pxW = grid.width * CELL_PX_WIDTH;
    const pxH = grid.height * CELL_PX_HEIGHT;
    const data = new Uint8ClampedArray(pxW * pxH * 4);

    for (let i = 0; i < data.length; i += 4) {
      data[i] = bg[0];
      data[i + 1] = bg[1];
      data[i + 2] = bg[2];
      data[i + 3] = 255;
    }

    const stride = pxW * 4;
    for (let y = 0; y < grid.height; y += 1) {
      const baseY = y * CELL_PX_HEIGHT;
      const gridRowBase = y * grid.width;
      for (let x = 0; x < grid.width; x += 1) {
        const cell = grid.cells[gridRowBase + x];
        if (cell.ch === " ") {
          continue;
        }
        const glyph = getGlyph8x16(cell.ch);
        const fg = cell.fg || defaultFg;
        const baseX = x * CELL_PX_WIDTH;

        for (let rowIdx = 0; rowIdx < 16; rowIdx += 1) {
          const bits = glyph[rowIdx];
          if (bits === 0) {
            continue;
          }
          const rowOffset = (baseY + rowIdx) * stride + baseX * 4;
          for (let col = 0; col < 8; col += 1) {
            if ((bits & (0x80 >> col)) !== 0) {
              const p = rowOffset + col * 4;
              data[p] = fg[0];
              data[p + 1] = fg[1];
              data[p + 2] = fg[2];
              data[p + 3] = 255;
            }
          }
        }
      }
    }

    return { width: pxW, height: pxH, data: data };
  }

  function mp4TargetDimensions(srcW, srcH) {
    const maxW = srcW >= srcH ? MAX_MP4_LONG_EDGE : MAX_MP4_SHORT_EDGE;
    const maxH = srcW >= srcH ? MAX_MP4_SHORT_EDGE : MAX_MP4_LONG_EDGE;

    if (srcW <= maxW && srcH <= maxH) {
      return {
        width: Math.max(2, srcW & ~1),
        height: Math.max(2, srcH & ~1)
      };
    }

    const scale = Math.min(maxW / srcW, maxH / srcH);
    const dstW = Math.max(2, Math.min(maxW, Math.floor(srcW * scale) & ~1));
    const dstH = Math.max(2, Math.min(maxH, Math.floor(srcH * scale) & ~1));
    return { width: dstW, height: dstH };
  }

  /* ==================== ISO BMFF H.264 MP4 MUXER ==================== */

  function asciiBytes(str) {
    const out = new Uint8Array(str.length);
    for (let i = 0; i < str.length; i += 1) {
      out[i] = str.charCodeAt(i) & 0xff;
    }
    return out;
  }

  function u16be(val) {
    return new Uint8Array([(val >>> 8) & 0xff, val & 0xff]);
  }

  function u32be(val) {
    const v = val >>> 0;
    return new Uint8Array([
      (v >>> 24) & 0xff,
      (v >>> 16) & 0xff,
      (v >>> 8) & 0xff,
      v & 0xff
    ]);
  }

  function concatBytes(parts) {
    let total = 0;
    for (let i = 0; i < parts.length; i += 1) {
      total += parts[i].byteLength;
    }
    const out = new Uint8Array(total);
    let offset = 0;
    for (let i = 0; i < parts.length; i += 1) {
      const part = parts[i];
      out.set(part instanceof Uint8Array ? part : new Uint8Array(part), offset);
      offset += part.byteLength;
    }
    return out;
  }

  function makeBox(type, payloadParts) {
    const payload = Array.isArray(payloadParts) ? concatBytes(payloadParts) : payloadParts;
    const size = 8 + payload.byteLength;
    const out = new Uint8Array(size);
    out.set(u32be(size), 0);
    out.set(asciiBytes(type), 4);
    out.set(payload, 8);
    return out;
  }

  function makeFullBox(type, version, flags, payloadParts) {
    const header = new Uint8Array([
      version & 0xff,
      (flags >>> 16) & 0xff,
      (flags >>> 8) & 0xff,
      flags & 0xff
    ]);
    const parts = Array.isArray(payloadParts) ? [header].concat(payloadParts) : [header, payloadParts];
    return makeBox(type, parts);
  }

  function unityMatrixBytes() {
    return concatBytes([
      u32be(0x00010000), u32be(0), u32be(0),
      u32be(0), u32be(0x00010000), u32be(0),
      u32be(0), u32be(0), u32be(0x40000000)
    ]);
  }

  function splitAnnexBNals(stream) {
    const bytes = stream instanceof Uint8Array ? stream : new Uint8Array(stream);
    const starts = [];
    let i = 0;
    while (i + 2 < bytes.length) {
      if (
        i + 3 < bytes.length &&
        bytes[i] === 0 &&
        bytes[i + 1] === 0 &&
        bytes[i + 2] === 0 &&
        bytes[i + 3] === 1
      ) {
        starts.push([i, i + 4]);
        i += 4;
      } else if (bytes[i] === 0 && bytes[i + 1] === 0 && bytes[i + 2] === 1) {
        starts.push([i, i + 3]);
        i += 3;
      } else {
        i += 1;
      }
    }

    const nals = [];
    for (let idx = 0; idx < starts.length; idx += 1) {
      const payloadStart = starts[idx][1];
      let payloadEnd = idx + 1 < starts.length ? starts[idx + 1][0] : bytes.length;
      while (payloadEnd > payloadStart && bytes[payloadEnd - 1] === 0) {
        payloadEnd -= 1;
      }
      if (payloadEnd > payloadStart) {
        nals.push(bytes.subarray(payloadStart, payloadEnd));
      }
    }
    return nals;
  }

  function buildAvcCFromSpsPps(sps, pps) {
    const spsBytes = sps instanceof Uint8Array ? sps : new Uint8Array(sps);
    const ppsBytes = pps instanceof Uint8Array ? pps : new Uint8Array(pps);
    const profile = spsBytes.length > 1 ? spsBytes[1] : 0x42;
    const compat = spsBytes.length > 2 ? spsBytes[2] : 0xe0;
    const level = spsBytes.length > 3 ? spsBytes[3] : 0x1f;
    return concatBytes([
      new Uint8Array([1, profile, compat, level, 0xff, 0xe1]),
      u16be(spsBytes.byteLength),
      spsBytes,
      new Uint8Array([1]),
      u16be(ppsBytes.byteLength),
      ppsBytes
    ]);
  }

  function muxAvcToMp4(params) {
    if (!params || !Array.isArray(params.samples) || params.samples.length === 0) {
      throw new Error("muxAvcToMp4 requires at least one video sample.");
    }
    const width = params.width | 0;
    const height = params.height | 0;
    const timescale = (params.timescale | 0) || 1000;
    const avcC =
      params.avcC instanceof Uint8Array
        ? params.avcC
        : params.avcC
          ? new Uint8Array(params.avcC)
          : null;
    if (!avcC || avcC.byteLength < 7) {
      throw new Error("muxAvcToMp4 requires a valid avcC decoder configuration record.");
    }
    if (width <= 0 || height <= 0) {
      throw new Error("muxAvcToMp4 requires positive width and height.");
    }

    const samples = params.samples;
    const sampleDataList = new Array(samples.length);
    const durations = new Array(samples.length);
    const syncIndices = [];
    let totalDuration = 0;

    for (let i = 0; i < samples.length; i += 1) {
      const s = samples[i];
      const data = s.data instanceof Uint8Array ? s.data : new Uint8Array(s.data);
      const dur = Math.max(1, Math.round(Number(s.durationMs) || 33));
      sampleDataList[i] = data;
      durations[i] = dur;
      totalDuration += dur;
      if (s.isKey) {
        syncIndices.push(i + 1);
      }
    }
    if (syncIndices.length === 0) {
      syncIndices.push(1);
    }

    // 1. ftyp box
    const ftyp = makeBox("ftyp", [
      asciiBytes("isom"),
      u32be(512),
      asciiBytes("isom"),
      asciiBytes("iso2"),
      asciiBytes("avc1"),
      asciiBytes("mp41")
    ]);

    // 2. mdat box
    const mdatDataOffset = ftyp.byteLength + 8;
    const mdat = makeBox("mdat", sampleDataList);

    // 3. moov box
    const mvhd = makeFullBox("mvhd", 0, 0, [
      u32be(0), // creation_time
      u32be(0), // modification_time
      u32be(timescale),
      u32be(totalDuration),
      u32be(0x00010000), // rate 1.0
      u16be(0x0100), // volume 1.0
      new Uint8Array(10), // reserved
      unityMatrixBytes(),
      new Uint8Array(24), // pre_defined
      u32be(2) // next_track_ID
    ]);

    const tkhd = makeFullBox("tkhd", 0, 0x000003, [
      u32be(0), // creation_time
      u32be(0), // modification_time
      u32be(1), // track_ID
      u32be(0), // reserved
      u32be(totalDuration),
      new Uint8Array(8), // reserved
      u16be(0), // layer
      u16be(0), // alternate_group
      u16be(0), // volume (0 for video)
      u16be(0), // reserved
      unityMatrixBytes(),
      u32be((width << 16) >>> 0),
      u32be((height << 16) >>> 0)
    ]);

    const mdhd = makeFullBox("mdhd", 0, 0, [
      u32be(0), // creation_time
      u32be(0), // modification_time
      u32be(timescale),
      u32be(totalDuration),
      u16be(0x55c4), // language 'und'
      u16be(0) // pre_defined
    ]);

    const hdlr = makeFullBox("hdlr", 0, 0, [
      u32be(0), // pre_defined
      asciiBytes("vide"),
      new Uint8Array(12), // reserved
      asciiBytes("VideoHandler\0")
    ]);

    const vmhd = makeFullBox("vmhd", 0, 0x000001, [
      u16be(0), // graphicsmode
      u16be(0), u16be(0), u16be(0) // opcolor
    ]);

    const urlBox = makeFullBox("url ", 0, 0x000001, new Uint8Array(0));
    const dref = makeFullBox("dref", 0, 0, [u32be(1), urlBox]);
    const dinf = makeBox("dinf", [dref]);

    const avcCBox = makeBox("avcC", [avcC]);
    const avc1 = makeBox("avc1", [
      new Uint8Array(6), // reserved
      u16be(1), // data_reference_index
      new Uint8Array(16), // pre_defined + reserved + pre_defined[3]
      u16be(width),
      u16be(height),
      u32be(0x00480000), // horizresolution 72 dpi
      u32be(0x00480000), // vertresolution 72 dpi
      u32be(0), // reserved
      u16be(1), // frame_count
      new Uint8Array(32), // compressorname
      u16be(0x0018), // depth
      u16be(0xffff), // pre_defined = -1
      avcCBox
    ]);

    const stsd = makeFullBox("stsd", 0, 0, [u32be(1), avc1]);

    // stts (run-length encode durations)
    const sttsRuns = [];
    for (let i = 0; i < durations.length; i += 1) {
      const d = durations[i];
      if (sttsRuns.length > 0 && sttsRuns[sttsRuns.length - 1].delta === d) {
        sttsRuns[sttsRuns.length - 1].count += 1;
      } else {
        sttsRuns.push({ count: 1, delta: d });
      }
    }
    const sttsParts = [u32be(sttsRuns.length)];
    for (let i = 0; i < sttsRuns.length; i += 1) {
      sttsParts.push(u32be(sttsRuns[i].count), u32be(sttsRuns[i].delta));
    }
    const stts = makeFullBox("stts", 0, 0, sttsParts);

    // stss (sync samples)
    const stssParts = [u32be(syncIndices.length)];
    for (let i = 0; i < syncIndices.length; i += 1) {
      stssParts.push(u32be(syncIndices[i]));
    }
    const stss = makeFullBox("stss", 0, 0, stssParts);

    // stsc (single chunk holding all samples)
    const stsc = makeFullBox("stsc", 0, 0, [
      u32be(1),
      u32be(1),
      u32be(samples.length),
      u32be(1)
    ]);

    // stsz
    const stszParts = [u32be(0), u32be(samples.length)];
    for (let i = 0; i < sampleDataList.length; i += 1) {
      stszParts.push(u32be(sampleDataList[i].byteLength));
    }
    const stsz = makeFullBox("stsz", 0, 0, stszParts);

    // stco (single chunk offset pointing to first byte of mdat payload)
    const stco = makeFullBox("stco", 0, 0, [u32be(1), u32be(mdatDataOffset)]);

    const stbl = makeBox("stbl", [stsd, stts, stss, stsc, stsz, stco]);
    const minf = makeBox("minf", [vmhd, dinf, stbl]);
    const mdia = makeBox("mdia", [mdhd, hdlr, minf]);
    const trak = makeBox("trak", [tkhd, mdia]);
    const moov = makeBox("moov", [mvhd, trak]);

    return concatBytes([ftyp, mdat, moov]);
  }

  /* ==================== CLI FORMATTING HELPERS ==================== */

  function formatElapsed(totalSeconds) {
    const secs = Math.max(0, Math.floor(Number(totalSeconds) || 0));
    const minutes = Math.floor(secs / 60);
    const rem = secs % 60;
    const mm = minutes < 10 ? "0" + minutes : String(minutes);
    const ss = rem < 10 ? "0" + rem : String(rem);
    return mm + ":" + ss;
  }

  function formatProgressBar(percent, width) {
    const barW = width || 28;
    const clamped = Math.max(0, Math.min(100, Math.round(Number(percent) || 0)));
    const filled = Math.min(barW, Math.floor((clamped * barW + 50) / 100));
    const empty = Math.max(0, barW - filled);
    const pctStr = String(clamped).padStart(3, " ");
    return "[" + "#".repeat(filled) + ".".repeat(empty) + "]  " + pctStr + "%";
  }

  function formatSavedSummary(stem, extensions) {
    if (!extensions || extensions.length === 0) {
      return "Saved.";
    }
    if (extensions.length === 1) {
      return "Saved: " + stem + extensions[0];
    }
    return "Saved: " + stem + " (" + extensions.join(", ") + ")";
  }

  const AzciiCore = {
    ASCII_RAMP: ASCII_RAMP,
    BRIGHTNESS_LUT: BRIGHTNESS_LUT,
    CELL_PX_WIDTH: CELL_PX_WIDTH,
    CELL_PX_HEIGHT: CELL_PX_HEIGHT,
    MAX_MP4_LONG_EDGE: MAX_MP4_LONG_EDGE,
    MAX_MP4_SHORT_EDGE: MAX_MP4_SHORT_EDGE,
    DEFAULT_BG_RGB: DEFAULT_BG_RGB,
    DEFAULT_FG_RGB: DEFAULT_FG_RGB,
    LIGHT_BG_RGB: LIGHT_BG_RGB,
    LIGHT_FG_RGB: LIGHT_FG_RGB,
    GLYPHS_8X16: GLYPHS_8X16,
    FALLBACK_GLYPH_8X16: FALLBACK_GLYPH_8X16,
    brightnessToChar: brightnessToChar,
    rgbLuminance: rgbLuminance,
    fitAsciiDimensions: fitAsciiDimensions,
    createFilledGrid: createFilledGrid,
    cloneGrid: cloneGrid,
    rgbaToAsciiGrid: rgbaToAsciiGrid,
    isValidFileNameChar: isValidFileNameChar,
    validateFileName: validateFileName,
    formatPlainText: formatPlainText,
    formatGridAnsi: formatGridAnsi,
    formatGridDiff: formatGridDiff,
    formatPhotoCast: formatPhotoCast,
    CastRecorder: CastRecorder,
    parseCast: parseCast,
    ansi256ToRgb: ansi256ToRgb,
    createScreenState: createScreenState,
    applyAnsiOutput: applyAnsiOutput,
    getGlyph8x16: getGlyph8x16,
    rasterizeGridToRgba: rasterizeGridToRgba,
    mp4TargetDimensions: mp4TargetDimensions,
    splitAnnexBNals: splitAnnexBNals,
    buildAvcCFromSpsPps: buildAvcCFromSpsPps,
    muxAvcToMp4: muxAvcToMp4,
    formatElapsed: formatElapsed,
    formatProgressBar: formatProgressBar,
    formatSavedSummary: formatSavedSummary
  };

  if (typeof module !== "undefined" && module.exports) {
    module.exports = AzciiCore;
  }
  if (globalScope) {
    globalScope.AzciiCore = AzciiCore;
  }
})(typeof window !== "undefined" ? window : typeof globalThis !== "undefined" ? globalThis : this);
