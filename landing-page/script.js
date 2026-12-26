/* ==========================================================================
   azcii Landing Page — Interactive Controller
   - Bilingual EN / ES auto-detection + localStorage persistence
   - Hero quick-start tabs with OS auto-detection + clipboard copy (file:// safe)
   - Stepped scroll reveals with anchor-jump & passive scroll coverage
   - Pure-white editorial lightbox supporting single media, 0.5s dual pairs, and slots
   ========================================================================== */

(function () {
  "use strict";

  const LANG_STORAGE_KEY = "azcii_lang";

  const I18N = {
    en: {
      "meta.title": "azcii — Terminal ASCII Camera",
      "meta.description":
        "Webcam rendered in live ASCII inside your terminal. Capture photos, record MP4 and asciicast videos, and play them back natively.",

      "nav.skip": "Skip to content",
      "nav.primaryAria": "Primary navigation",
      "nav.homeAria": "azcii home",
      "nav.web": "Web",
      "nav.about": "About",
      "nav.workflow": "Workflow",
      "nav.videos": "Videos",
      "nav.photos": "Photos",
      "nav.github": "GitHub",
      "nav.menuOpenAria": "Open menu",
      "nav.menuCloseAria": "Close menu",
      "nav.langSwitchAria": "Language switcher",
      "nav.langEnTitle": "English",
      "nav.langEsTitle": "Spanish",

      "copy.btn": "Copy",
      "copy.copied": "Copied",
      "copy.aria": "Copy command",

      "hero.titlePre": "LIVE",
      "hero.titlePost": "ASCII",
      "hero.titleSub": "TERMINAL CAMERA",
      "hero.subtitle": "Webcam to terminal. Photos, MP4, cast, built-in player.",
      "hero.platformsAria": "Supported operating systems",
      "hero.quickLabel": "Quick install",
      "hero.tabSource": "Source",
      "hero.releasesLink": "Releases",
      "hero.installLabel": "INSTALL",
      "hero.npxLabel": "NO INSTALL",
      "hero.linuxDepsLabel": "LINUX DEPS",
      "hero.runLabel": "RUN",
      "hero.videoPill": "COLOR · TERMINAL",
      "hero.videoLive": "LIVE",
      "hero.videoTitle": "Color Terminal Capture",
      "hero.videoCaption":
        "Video recorded with azcii. azcii captures real colors and renders them live in the terminal.",
      "hero.videoAria": "Open color terminal video preview",
      "os.all": "ALL OS",

      "web.badge": "BROWSER · LIVE",
      "web.title": "Try azcii on the web",
      "web.body": "azcii is now available on the web.",
      "web.note":
        "Live webcam ASCII, photo & video export, built-in .cast/.txt player, and dark/light mode — no install needed.",
      "web.cta": "Open azcii web ↗",

      "about.rail": "WHAT IS AZCII",
      "about.title": "WHY AZCII?",
      "about.body":
        "Native Rust webcam camera rendered directly inside your shell — zero external players.",
      "about.s1Label": "Render",
      "about.s1Val": "Truecolor / 256 · 2:1 ratio",
      "about.s2Label": "Timer",
      "about.s2Val": "0s · 3s · 5s · 10s",
      "about.s3Label": "Export",
      "about.s3Val": "PNG · MP4 · CAST · TXT",
      "about.s4Label": "Player",
      "about.s4Val": "Built-in .cast & .txt",
      "about.stat1": "export formats",
      "about.stat2": "desktop OS",
      "about.stat3": "min terminal",
      "about.stat4": "extra players",

      "workflow.title": "WORKFLOW",
      "workflow.videoTitle": "Usage Walkthrough",
      "workflow.videoSub": "Run · Frame · Shoot · Replay",
      "workflow.videoAria": "Preview workflow video",
      "workflow.keyMode": "Mode",
      "workflow.keyCapture": "Capture",
      "workflow.keyPlay": "Play / Pause",
      "workflow.keyQuit": "Quit",

      "videos.title": "VIDEO GALLERY",
      "videos.v1Title": "Monochrome Capture",
      "videos.v1Sub": "Black & white ASCII video recorded with azcii",
      "videos.openAria": "Open video preview",

      "photos.title": "PHOTO GALLERY",
      "photos.p9Title": "Featured Frame",
      "photos.p9Sub": "16:9 ASCII photograph captured with azcii",
      "photos.pairATitle": "Dual Frame I",
      "photos.pairBTitle": "Dual Frame II",
      "photos.pairCTitle": "Dual Frame III",
      "photos.pairSub": "Two-frame stop-motion pair alternating every 0.5s",
      "photos.p1Title": "Still 01",
      "photos.p2Title": "Still 02",
      "photos.p10Title": "Still 10",
      "photos.singleSub": "16:9 ASCII still photograph captured with azcii",
      "photos.openAria": "Open photo preview",

      "lightbox.goBack": "[ GO BACK ]",
      "lightbox.prevAria": "Previous",
      "lightbox.nextAria": "Next",
      "lightbox.typeVideo": "VIDEO",
      "lightbox.typePhoto": "PHOTO",
      "lightbox.pairDisclaimer":
        "This sequence was created purely for visual showcase and cannot be generated with azcii.",
      "lightbox.placeholderBadge": "MEDIA SLOT",
      "lightbox.placeholderVideoHint":
        "Set data-media-src=\"media/clip.mp4\" on this card or insert a <video> tag.",
      "lightbox.placeholderPhotoHint":
        "Set data-media-src=\"media/photo.png\" on this card or insert an <img> tag.",

      "footer.license": "azcii · MIT License"
    },

    es: {
      "meta.title": "azcii — Cámara ASCII de Terminal",
      "meta.description":
        "Webcam renderizada en arte ASCII en vivo dentro de tu terminal. Captura fotos, graba MP4 o asciicast y reprodúcelo nativamente.",

      "nav.skip": "Ir al contenido",
      "nav.primaryAria": "Navegación principal",
      "nav.homeAria": "Inicio de azcii",
      "nav.web": "Web",
      "nav.about": "Acerca",
      "nav.workflow": "Flujo",
      "nav.videos": "Videos",
      "nav.photos": "Fotos",
      "nav.github": "GitHub",
      "nav.menuOpenAria": "Abrir menú",
      "nav.menuCloseAria": "Cerrar menú",
      "nav.langSwitchAria": "Selector de idioma",
      "nav.langEnTitle": "Inglés",
      "nav.langEsTitle": "Español",

      "copy.btn": "Copiar",
      "copy.copied": "Copiado",
      "copy.aria": "Copiar comando",

      "hero.titlePre": "EN VIVO",
      "hero.titlePost": "ASCII",
      "hero.titleSub": "CÁMARA TERMINAL",
      "hero.subtitle": "Webcam a terminal. Fotos, MP4, cast y reproductor nativo.",
      "hero.platformsAria": "Sistemas operativos compatibles",
      "hero.quickLabel": "Instalación rápida",
      "hero.tabSource": "Código",
      "hero.releasesLink": "Releases",
      "hero.installLabel": "INSTALAR",
      "hero.npxLabel": "SIN INSTALAR",
      "hero.linuxDepsLabel": "DEPS LINUX",
      "hero.runLabel": "USAR",
      "hero.videoPill": "COLOR · TERMINAL",
      "hero.videoLive": "VIVO",
      "hero.videoTitle": "Captura a Color en Terminal",
      "hero.videoCaption":
        "Video grabado con azcii. azcii es capaz de capturar colores y mostrarlos en terminal.",
      "hero.videoAria": "Abrir vista previa del video a color en terminal",
      "os.all": "TODOS",

      "web.badge": "NAVEGADOR · VIVO",
      "web.title": "Prueba azcii en web",
      "web.body": "Ahora azcii está disponible en web",
      "web.note":
        "Cámara ASCII en vivo, exportación de foto y video, visor .cast/.txt integrado y modo oscuro/claro — sin instalar nada.",
      "web.cta": "Abrir azcii web ↗",

      "about.rail": "QUÉ ES AZCII",
      "about.title": "¿POR QUÉ AZCII?",
      "about.body":
        "Cámara webcam nativa en Rust renderizada en tu consola — sin reproductores externos.",
      "about.s1Label": "Render",
      "about.s1Val": "Truecolor / 256 · aspecto 2:1",
      "about.s2Label": "Timer",
      "about.s2Val": "0s · 3s · 5s · 10s",
      "about.s3Label": "Exportar",
      "about.s3Val": "PNG · MP4 · CAST · TXT",
      "about.s4Label": "Visor",
      "about.s4Val": ".cast y .txt integrados",
      "about.stat1": "formatos",
      "about.stat2": "sistemas OS",
      "about.stat3": "terminal mín.",
      "about.stat4": "apps extra",

      "workflow.title": "FLUJO DE USO",
      "workflow.videoTitle": "Demostración de Uso",
      "workflow.videoSub": "Ejecuta · Encuadra · Captura · Reproduce",
      "workflow.videoAria": "Ver video de flujo de uso",
      "workflow.keyMode": "Modo",
      "workflow.keyCapture": "Capturar",
      "workflow.keyPlay": "Pausa / Play",
      "workflow.keyQuit": "Salir",

      "videos.title": "GALERÍA DE VIDEOS",
      "videos.v1Title": "Captura Monocromática",
      "videos.v1Sub": "Video ASCII en blanco y negro grabado con azcii",
      "videos.openAria": "Abrir vista previa del video",

      "photos.title": "GALERÍA DE FOTOS",
      "photos.p9Title": "Cuadro Destacado",
      "photos.p9Sub": "Fotografía ASCII 16:9 capturada con azcii",
      "photos.pairATitle": "Par Stop-Motion I",
      "photos.pairBTitle": "Par Stop-Motion II",
      "photos.pairCTitle": "Par Stop-Motion III",
      "photos.pairSub": "Par de dos cuadros que alterna cada 0.5s",
      "photos.p1Title": "Captura 01",
      "photos.p2Title": "Captura 02",
      "photos.p10Title": "Captura 10",
      "photos.singleSub": "Fotografía ASCII 16:9 capturada con azcii",
      "photos.openAria": "Abrir vista previa de la foto",

      "lightbox.goBack": "[ VOLVER ]",
      "lightbox.prevAria": "Anterior",
      "lightbox.nextAria": "Siguiente",
      "lightbox.typeVideo": "VIDEO",
      "lightbox.typePhoto": "FOTO",
      "lightbox.pairDisclaimer":
        "Esta secuencia fue creada solo para que se vea bien; no es posible generarla con azcii.",
      "lightbox.placeholderBadge": "ESPACIO MULTIMEDIA",
      "lightbox.placeholderVideoHint":
        "Asigna data-media-src=\"media/clip.mp4\" en esta tarjeta o inserta una etiqueta <video>.",
      "lightbox.placeholderPhotoHint":
        "Asigna data-media-src=\"media/foto.png\" en esta tarjeta o inserta una etiqueta <img>.",

      "footer.license": "azcii · Licencia MIT"
    }
  };

  let currentLang = "en";

  function safeStorageGet(key) {
    try {
      return window.localStorage.getItem(key);
    } catch (_) {
      return null;
    }
  }

  function safeStorageSet(key, value) {
    try {
      window.localStorage.setItem(key, value);
    } catch (_) {
      /* Ignore storage restrictions on file:// or private sessions */
    }
  }

  function detectInitialLanguage() {
    const saved = safeStorageGet(LANG_STORAGE_KEY);
    if (saved === "en" || saved === "es") {
      return saved;
    }

    const candidates = Array.isArray(navigator.languages) && navigator.languages.length > 0
      ? navigator.languages
      : [navigator.language || "en"];

    for (let i = 0; i < candidates.length; i += 1) {
      const code = String(candidates[i] || "").toLowerCase();
      if (code.startsWith("es")) {
        return "es";
      }
      if (code.startsWith("en")) {
        return "en";
      }
    }

    return "en";
  }

  function t(key) {
    const dict = I18N[currentLang] || I18N.en;
    return Object.prototype.hasOwnProperty.call(dict, key) ? dict[key] : I18N.en[key] || key;
  }

  function applyTranslations(lang) {
    currentLang = lang === "es" ? "es" : "en";
    document.documentElement.lang = currentLang;
    document.title = t("meta.title");

    const metaDesc = document.querySelector('meta[name="description"]');
    if (metaDesc) {
      metaDesc.setAttribute("content", t("meta.description"));
    }

    document.querySelectorAll("[data-i18n]").forEach(function (el) {
      const key = el.getAttribute("data-i18n");
      if (key) {
        el.textContent = t(key);
      }
    });

    document.querySelectorAll("[data-i18n-aria]").forEach(function (el) {
      const key = el.getAttribute("data-i18n-aria");
      if (key) {
        el.setAttribute("aria-label", t(key));
      }
    });

    document.querySelectorAll("[data-i18n-title]").forEach(function (el) {
      const key = el.getAttribute("data-i18n-title");
      if (key) {
        el.setAttribute("title", t(key));
      }
    });

    document.querySelectorAll("[data-lang-btn]").forEach(function (btn) {
      const isMatch = btn.getAttribute("data-lang-btn") === currentLang;
      btn.setAttribute("aria-pressed", String(isMatch));
    });

    const menuToggle = document.getElementById("menu-toggle");
    if (menuToggle) {
      const isOpen = menuToggle.getAttribute("aria-expanded") === "true";
      menuToggle.setAttribute("aria-label", t(isOpen ? "nav.menuCloseAria" : "nav.menuOpenAria"));
    }

    if (activeLightboxTrigger) {
      renderLightboxContent(activeLightboxTrigger);
    }
  }

  function initLanguageSwitcher() {
    applyTranslations(detectInitialLanguage());

    document.querySelectorAll("[data-lang-btn]").forEach(function (btn) {
      btn.addEventListener("click", function () {
        const chosen = btn.getAttribute("data-lang-btn");
        if (chosen === "en" || chosen === "es") {
          safeStorageSet(LANG_STORAGE_KEY, chosen);
          applyTranslations(chosen);
        }
      });
    });
  }

  /* ==================== MOBILE NAVIGATION ==================== */
  function initMobileMenu() {
    const toggle = document.getElementById("menu-toggle");
    const drawer = document.getElementById("mobile-drawer");
    if (!toggle || !drawer) {
      return;
    }

    function setOpen(open) {
      toggle.setAttribute("aria-expanded", String(open));
      toggle.setAttribute("aria-label", t(open ? "nav.menuCloseAria" : "nav.menuOpenAria"));
      drawer.hidden = !open;
    }

    toggle.addEventListener("click", function () {
      const isOpen = toggle.getAttribute("aria-expanded") === "true";
      setOpen(!isOpen);
    });

    drawer.querySelectorAll("a").forEach(function (link) {
      link.addEventListener("click", function () {
        setOpen(false);
      });
    });

    document.addEventListener("keydown", function (event) {
      if (event.key === "Escape" && !drawer.hidden) {
        setOpen(false);
        toggle.focus();
      }
    });
  }

  /* ==================== STEPPED SCROLL REVEAL ==================== */
  function initScrollReveal() {
    const items = Array.prototype.slice.call(document.querySelectorAll(".reveal"));
    if (!items.length) {
      return;
    }

    const reducedMotion = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (reducedMotion || typeof window.IntersectionObserver === "undefined") {
      items.forEach(function (el) {
        el.classList.add("is-visible");
      });
      return;
    }

    const observer = new IntersectionObserver(
      function (entries) {
        entries.forEach(function (entry) {
          if (entry.isIntersecting) {
            markVisible(entry.target);
          }
        });
      },
      { threshold: 0.12, rootMargin: "0px 0px -24px 0px" }
    );

    function markVisible(el) {
      if (!el.classList.contains("is-visible")) {
        el.classList.add("is-visible");
      }
      observer.unobserve(el);
    }

    function revealUpToViewport() {
      const cutoff = window.innerHeight * 1.05;
      items.forEach(function (el) {
        if (el.classList.contains("is-visible")) {
          return;
        }
        if (el.getBoundingClientRect().top <= cutoff) {
          markVisible(el);
        }
      });
    }

    function revealTargetAndAbove(hash) {
      if (!hash || hash === "#") {
        return;
      }
      const id = hash.charAt(0) === "#" ? hash.slice(1) : hash;
      if (!id) {
        return;
      }
      const target = document.getElementById(id);
      if (!target) {
        return;
      }

      const targetRect = target.getBoundingClientRect();
      const targetBottomDoc = Math.max(
        targetRect.bottom + window.scrollY,
        targetRect.top + window.scrollY + window.innerHeight
      );

      items.forEach(function (el) {
        if (el.classList.contains("is-visible")) {
          return;
        }
        const elTopDoc = el.getBoundingClientRect().top + window.scrollY;
        if (target === el || target.contains(el) || elTopDoc <= targetBottomDoc) {
          markVisible(el);
        }
      });
    }

    items.forEach(function (el) {
      observer.observe(el);
    });

    if (window.location.hash) {
      revealTargetAndAbove(window.location.hash);
    }
    revealUpToViewport();

    document.querySelectorAll('a[href^="#"]').forEach(function (link) {
      link.addEventListener("click", function () {
        const href = link.getAttribute("href");
        if (href && href.length > 1) {
          revealTargetAndAbove(href);
        }
      });
    });

    window.addEventListener("hashchange", function () {
      revealTargetAndAbove(window.location.hash);
      revealUpToViewport();
    });

    let scrollTicking = false;
    window.addEventListener(
      "scroll",
      function () {
        if (scrollTicking) {
          return;
        }
        scrollTicking = true;
        window.requestAnimationFrame(function () {
          scrollTicking = false;
          revealUpToViewport();
        });
      },
      { passive: true }
    );
  }

  /* ==================== TAB GROUPS & CLIPBOARD ==================== */
  function wireTabGroup(tabAttr, panelAttr) {
    const tabs = document.querySelectorAll("[" + tabAttr + "]");
    const panels = document.querySelectorAll("[" + panelAttr + "]");
    if (!tabs.length) {
      return null;
    }

    function activate(tabId) {
      tabs.forEach(function (tab) {
        const active = tab.getAttribute(tabAttr) === tabId;
        tab.setAttribute("aria-selected", String(active));
        tab.setAttribute("tabindex", active ? "0" : "-1");
      });

      panels.forEach(function (panel) {
        const active = panel.getAttribute(panelAttr) === tabId;
        panel.hidden = !active;
      });
    }

    tabs.forEach(function (tab, index) {
      tab.addEventListener("click", function () {
        activate(tab.getAttribute(tabAttr));
      });

      tab.addEventListener("keydown", function (event) {
        if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
          event.preventDefault();
          const dir = event.key === "ArrowRight" ? 1 : -1;
          const nextTab = tabs[(index + dir + tabs.length) % tabs.length];
          activate(nextTab.getAttribute(tabAttr));
          nextTab.focus();
        }
      });
    });

    return activate;
  }

  function detectDefaultHeroTab() {
    const ua = String(navigator.userAgent || "").toLowerCase();
    const platform = String(navigator.platform || "").toLowerCase();
    const combined = ua + " " + platform;

    if (combined.indexOf("win") !== -1) {
      return "powershell";
    }
    if (combined.indexOf("mac") !== -1 && !/iphone|ipad|ipod/.test(combined)) {
      return "homebrew";
    }
    if (combined.indexOf("linux") !== -1 && combined.indexOf("android") === -1) {
      return "shell";
    }
    return "homebrew";
  }

  function copyTextFallback(text) {
    const textarea = document.createElement("textarea");
    textarea.value = text;
    textarea.setAttribute("readonly", "");
    textarea.style.position = "fixed";
    textarea.style.top = "-9999px";
    document.body.appendChild(textarea);
    textarea.select();
    let ok = false;
    try {
      ok = document.execCommand("copy");
    } catch (_) {
      ok = false;
    }
    document.body.removeChild(textarea);
    return ok;
  }

  function initCopyButtons() {
    document.querySelectorAll("[data-copy-target]").forEach(function (btn) {
      let resetTimer = null;

      btn.addEventListener("click", function () {
        const targetId = btn.getAttribute("data-copy-target");
        const codeEl = targetId ? document.getElementById(targetId) : null;
        if (!codeEl) {
          return;
        }

        const text = codeEl.textContent.trim();
        const label = btn.querySelector("[data-copy-label]");

        function markCopied() {
          btn.classList.add("is-copied");
          if (label) {
            label.textContent = t("copy.copied");
          }
          if (resetTimer) {
            window.clearTimeout(resetTimer);
          }
          resetTimer = window.setTimeout(function () {
            btn.classList.remove("is-copied");
            if (label) {
              label.textContent = t("copy.btn");
            }
          }, 1800);
        }

        if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
          navigator.clipboard.writeText(text).then(markCopied, function () {
            if (copyTextFallback(text)) {
              markCopied();
            }
          });
        } else if (copyTextFallback(text)) {
          markCopied();
        }
      });
    });
  }

  /* ==================== CRISP PROGRESSIVE MIPMAP ASCII GALLERY ==================== */
  function renderProgressiveMipmap(img, targetW, targetH) {
    const out = document.createElement("canvas");
    out.width = targetW;
    out.height = targetH;
    const outCtx = out.getContext("2d");
    if (!outCtx) {
      return out;
    }

    outCtx.fillStyle = "#000000";
    outCtx.fillRect(0, 0, targetW, targetH);

    const natW = img.naturalWidth || 0;
    const natH = img.naturalHeight || 0;
    if (natW <= 0 || natH <= 0 || targetW <= 0 || targetH <= 0) {
      return out;
    }

    const scale = Math.min(targetW / natW, targetH / natH);
    const drawW = Math.max(1, Math.round(natW * scale));
    const drawH = Math.max(1, Math.round(natH * scale));
    const offsetX = Math.floor((targetW - drawW) / 2);
    const offsetY = Math.floor((targetH - drawH) / 2);

    let src = img;
    let curW = natW;
    let curH = natH;

    while (curW > drawW * 1.85 || curH > drawH * 1.85) {
      const nextW = Math.max(drawW, Math.round(curW * 0.5));
      const nextH = Math.max(drawH, Math.round(curH * 0.5));
      const stepCanvas = document.createElement("canvas");
      stepCanvas.width = nextW;
      stepCanvas.height = nextH;
      const stepCtx = stepCanvas.getContext("2d");
      if (!stepCtx) {
        break;
      }
      stepCtx.imageSmoothingEnabled = true;
      stepCtx.imageSmoothingQuality = "high";
      stepCtx.drawImage(src, 0, 0, curW, curH, 0, 0, nextW, nextH);
      src = stepCanvas;
      curW = nextW;
      curH = nextH;
    }

    outCtx.imageSmoothingEnabled = true;
    outCtx.imageSmoothingQuality = "high";
    outCtx.drawImage(src, 0, 0, curW, curH, offsetX, offsetY, drawW, drawH);
    return out;
  }

  function paintCanvasFrame(targetCanvas, frameCanvas) {
    if (!targetCanvas || !frameCanvas) {
      return;
    }
    const ctx = targetCanvas.getContext("2d");
    if (!ctx) {
      return;
    }
    ctx.drawImage(frameCanvas, 0, 0);
  }

  function initCrispAsciiGallery() {
    const slots = Array.prototype.slice.call(
      document.querySelectorAll("#photo-gallery .photo-slot-real")
    );
    if (!slots.length) {
      return;
    }

    const reducedMotion =
      window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

    let pairPhase = 0;

    const entries = slots.map(function (slot) {
      let canvas = slot.querySelector(".ascii-sharp-canvas");
      if (!canvas) {
        canvas = document.createElement("canvas");
        canvas.className = "ascii-sharp-canvas";
        canvas.setAttribute("aria-hidden", "true");
        slot.insertBefore(canvas, slot.firstChild);
      }

      const imgs = Array.prototype.slice.call(slot.querySelectorAll("img"));
      return {
        slot: slot,
        canvas: canvas,
        imgs: imgs,
        isPair: imgs.length > 1,
        frames: [],
        hoverFrame: 0
      };
    });

    function renderEntry(entry) {
      const w = entry.slot.clientWidth;
      const h = entry.slot.clientHeight;
      if (w <= 0 || h <= 0 || !entry.imgs.length) {
        return;
      }

      const allReady = entry.imgs.every(function (img) {
        return img.complete && img.naturalWidth > 0;
      });
      if (!allReady) {
        return;
      }

      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const targetW = Math.max(1, Math.round(w * dpr));
      const targetH = Math.max(1, Math.round(h * dpr));

      entry.frames = entry.imgs.map(function (img) {
        return renderProgressiveMipmap(img, targetW, targetH);
      });

      entry.canvas.width = targetW;
      entry.canvas.height = targetH;

      const idx = entry.isPair ? (reducedMotion ? entry.hoverFrame : pairPhase) : 0;
      paintCanvasFrame(entry.canvas, entry.frames[idx] || entry.frames[0]);
      entry.slot.classList.add("has-crisp-canvas");
    }

    function renderAllEntries() {
      entries.forEach(renderEntry);
    }

    entries.forEach(function (entry) {
      entry.imgs.forEach(function (img) {
        if (!img.complete || img.naturalWidth === 0) {
          img.addEventListener("load", function () {
            renderEntry(entry);
          });
        }
      });

      if (entry.isPair && reducedMotion) {
        entry.slot.addEventListener("mouseenter", function () {
          entry.hoverFrame = 1;
          if (entry.frames[1]) {
            paintCanvasFrame(entry.canvas, entry.frames[1]);
          }
        });
        entry.slot.addEventListener("mouseleave", function () {
          entry.hoverFrame = 0;
          if (entry.frames[0]) {
            paintCanvasFrame(entry.canvas, entry.frames[0]);
          }
        });
        entry.slot.addEventListener("focus", function () {
          entry.hoverFrame = 1;
          if (entry.frames[1]) {
            paintCanvasFrame(entry.canvas, entry.frames[1]);
          }
        });
        entry.slot.addEventListener("blur", function () {
          entry.hoverFrame = 0;
          if (entry.frames[0]) {
            paintCanvasFrame(entry.canvas, entry.frames[0]);
          }
        });
      }

      renderEntry(entry);
    });

    if (!reducedMotion) {
      const pairEntries = entries.filter(function (entry) {
        return entry.isPair;
      });
      if (pairEntries.length) {
        window.setInterval(function () {
          pairPhase = pairPhase === 0 ? 1 : 0;
          pairEntries.forEach(function (entry) {
            if (entry.frames.length >= 2) {
              paintCanvasFrame(entry.canvas, entry.frames[pairPhase]);
            }
          });
        }, 500);
      }
    }

    window.addEventListener("load", renderAllEntries);

    let resizeTimer = null;
    window.addEventListener("resize", function () {
      if (resizeTimer) {
        window.clearTimeout(resizeTimer);
      }
      resizeTimer = window.setTimeout(function () {
        renderAllEntries();
        if (activeLightboxTrigger) {
          const lb = document.getElementById("media-lightbox");
          if (lb && !lb.hidden) {
            renderLightboxContent(activeLightboxTrigger);
          }
        }
      }, 150);
    });
  }

  /* ==================== PURE-WHITE EDITORIAL LIGHTBOX ==================== */
  let activeLightboxTrigger = null;
  let activeGroupItems = [];
  let activeGroupIndex = 0;
  let lightboxPairTimer = null;
  let lightboxRenderToken = 0;

  function clearLightboxPairTimer() {
    if (lightboxPairTimer) {
      window.clearInterval(lightboxPairTimer);
      lightboxPairTimer = null;
    }
  }

  function resolveTriggerMedia(trigger) {
    const mediaType = trigger.getAttribute("data-media-type") || "photo";
    const explicitSrc = (trigger.getAttribute("data-media-src") || "").trim();
    const explicitAltSrc = (trigger.getAttribute("data-media-src-alt") || "").trim();

    if (explicitSrc) {
      return { type: mediaType, src: explicitSrc, altSrc: explicitAltSrc };
    }

    const childVideo = trigger.querySelector("video");
    if (childVideo) {
      const videoSrc =
        childVideo.getAttribute("src") ||
        (childVideo.querySelector("source") && childVideo.querySelector("source").getAttribute("src")) ||
        "";
      if (videoSrc.trim()) {
        return { type: "video", src: videoSrc.trim(), altSrc: "" };
      }
    }

    const childImgs = trigger.querySelectorAll("img");
    if (childImgs.length > 0) {
      const firstSrc = (childImgs[0].getAttribute("src") || "").trim();
      const secondSrc = childImgs.length > 1 ? (childImgs[1].getAttribute("src") || "").trim() : "";
      if (firstSrc) {
        return { type: "photo", src: firstSrc, altSrc: secondSrc };
      }
    }

    return { type: mediaType, src: "", altSrc: "" };
  }

  function renderLightboxContent(trigger) {
    const formatEl = document.getElementById("lightbox-format");
    const typePillEl = document.getElementById("lightbox-type-pill");
    const noteEl = document.getElementById("lightbox-note");
    const stageEl = document.getElementById("lightbox-stage");
    const titleEl = document.getElementById("lightbox-title");
    const captionEl = document.getElementById("lightbox-caption");
    const prevBtn = document.getElementById("lightbox-prev");
    const nextBtn = document.getElementById("lightbox-next");

    if (!stageEl || !titleEl || !captionEl) {
      return;
    }

    clearLightboxPairTimer();
    lightboxRenderToken += 1;
    const renderToken = lightboxRenderToken;
    stageEl.classList.remove("has-crisp-canvas");

    const slotId = trigger.getAttribute("data-slot-id") || "";
    const format = trigger.getAttribute("data-format") || "";
    const titleKey = trigger.getAttribute("data-title-key") || "";
    const captionKey = trigger.getAttribute("data-caption-key") || "";
    const titleText = titleKey ? t(titleKey) : slotId;
    const captionText = captionKey ? t(captionKey) : "";

    const resolved = resolveTriggerMedia(trigger);
    const isDualPair = resolved.type === "photo" && Boolean(resolved.altSrc);

    if (formatEl) formatEl.textContent = format;
    if (typePillEl) {
      typePillEl.textContent = t(resolved.type === "video" ? "lightbox.typeVideo" : "lightbox.typePhoto");
    }
    if (noteEl) {
      if (isDualPair) {
        noteEl.textContent = t("lightbox.pairDisclaimer");
        noteEl.hidden = false;
      } else {
        noteEl.textContent = "";
        noteEl.hidden = true;
      }
    }
    titleEl.textContent = titleText;
    captionEl.textContent = captionText;

    while (stageEl.firstChild) {
      stageEl.removeChild(stageEl.firstChild);
    }

    if (resolved.src && resolved.type === "video") {
      const video = document.createElement("video");
      video.src = resolved.src;
      video.controls = true;
      video.loop = true;
      video.playsInline = true;
      video.autoplay = true;
      stageEl.appendChild(video);
    } else if (resolved.src && resolved.type === "photo" && resolved.altSrc) {
      const fallbackImg = document.createElement("img");
      fallbackImg.src = resolved.src;
      fallbackImg.alt = titleText;
      stageEl.appendChild(fallbackImg);

      const canvas = document.createElement("canvas");
      canvas.className = "ascii-sharp-canvas";
      canvas.setAttribute("aria-hidden", "true");
      stageEl.appendChild(canvas);

      const imgA = new Image();
      const imgB = new Image();
      imgA.src = resolved.src;
      imgB.src = resolved.altSrc;

      function tryDrawPair() {
        if (renderToken !== lightboxRenderToken) {
          return;
        }
        if (!imgA.complete || imgA.naturalWidth === 0 || !imgB.complete || imgB.naturalWidth === 0) {
          return;
        }

        window.requestAnimationFrame(function () {
          if (renderToken !== lightboxRenderToken) {
            return;
          }
          const w = stageEl.clientWidth;
          const h = stageEl.clientHeight;
          if (w <= 0 || h <= 0) {
            return;
          }

          const dpr = Math.min(window.devicePixelRatio || 1, 2);
          const targetW = Math.max(1, Math.round(w * dpr));
          const targetH = Math.max(1, Math.round(h * dpr));

          const frameA = renderProgressiveMipmap(imgA, targetW, targetH);
          const frameB = renderProgressiveMipmap(imgB, targetW, targetH);

          canvas.width = targetW;
          canvas.height = targetH;
          paintCanvasFrame(canvas, frameA);
          stageEl.classList.add("has-crisp-canvas");

          const reducedMotion =
            window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

          clearLightboxPairTimer();
          if (reducedMotion) {
            stageEl.onmouseenter = function () {
              paintCanvasFrame(canvas, frameB);
            };
            stageEl.onmouseleave = function () {
              paintCanvasFrame(canvas, frameA);
            };
          } else {
            stageEl.onmouseenter = null;
            stageEl.onmouseleave = null;
            let phase = 0;
            lightboxPairTimer = window.setInterval(function () {
              if (renderToken !== lightboxRenderToken) {
                clearLightboxPairTimer();
                return;
              }
              phase = phase === 0 ? 1 : 0;
              paintCanvasFrame(canvas, phase === 0 ? frameA : frameB);
            }, 500);
          }
        });
      }

      imgA.addEventListener("load", tryDrawPair);
      imgB.addEventListener("load", tryDrawPair);
      tryDrawPair();
    } else if (resolved.src && resolved.type === "photo") {
      const fallbackImg = document.createElement("img");
      fallbackImg.src = resolved.src;
      fallbackImg.alt = titleText;
      stageEl.appendChild(fallbackImg);

      const canvas = document.createElement("canvas");
      canvas.className = "ascii-sharp-canvas";
      canvas.setAttribute("aria-hidden", "true");
      stageEl.appendChild(canvas);

      function tryDrawSingle() {
        if (renderToken !== lightboxRenderToken) {
          return;
        }
        if (!fallbackImg.complete || fallbackImg.naturalWidth === 0) {
          return;
        }

        window.requestAnimationFrame(function () {
          if (renderToken !== lightboxRenderToken) {
            return;
          }
          const w = stageEl.clientWidth;
          const h = stageEl.clientHeight;
          if (w <= 0 || h <= 0) {
            return;
          }

          const dpr = Math.min(window.devicePixelRatio || 1, 2);
          const targetW = Math.max(1, Math.round(w * dpr));
          const targetH = Math.max(1, Math.round(h * dpr));

          const frame = renderProgressiveMipmap(fallbackImg, targetW, targetH);
          canvas.width = targetW;
          canvas.height = targetH;
          paintCanvasFrame(canvas, frame);
          stageEl.classList.add("has-crisp-canvas");
        });
      }

      fallbackImg.addEventListener("load", tryDrawSingle);
      tryDrawSingle();
    } else {
      const wrapper = document.createElement("div");
      wrapper.className = "lightbox-placeholder";

      const badge = document.createElement("span");
      badge.className = "lightbox-placeholder-badge";
      badge.textContent = t("lightbox.placeholderBadge") + " // " + slotId;

      const art = document.createElement("pre");
      art.className = "lightbox-placeholder-art";
      art.setAttribute("aria-hidden", "true");
      art.textContent =
        resolved.type === "video"
          ? "+----------------------------+\n|  [>]  AZCII VIDEO FRAME    |\n|       16:9 · READY         |\n+----------------------------+"
          : "+----------------------------+\n|  [+]  AZCII STILL FRAME    |\n|       16:9 · CONTACT SHEET |\n+----------------------------+";

      const hint = document.createElement("p");
      hint.className = "lightbox-placeholder-hint";
      hint.textContent =
        resolved.type === "video"
          ? t("lightbox.placeholderVideoHint")
          : t("lightbox.placeholderPhotoHint");

      wrapper.appendChild(badge);
      wrapper.appendChild(art);
      wrapper.appendChild(hint);
      stageEl.appendChild(wrapper);
    }

    const hasSiblings = activeGroupItems.length > 1;
    if (prevBtn) prevBtn.hidden = !hasSiblings;
    if (nextBtn) nextBtn.hidden = !hasSiblings;
  }

  function initLightbox() {
    const lightbox = document.getElementById("media-lightbox");
    const closeBtn = document.getElementById("lightbox-close");
    const prevBtn = document.getElementById("lightbox-prev");
    const nextBtn = document.getElementById("lightbox-next");
    const stageEl = document.getElementById("lightbox-stage");

    if (!lightbox || !closeBtn) {
      return;
    }

    let lastFocused = null;

    function openLightbox(trigger) {
      lastFocused = document.activeElement;
      const galleryName = trigger.getAttribute("data-gallery") || "";
      activeGroupItems = galleryName
        ? Array.prototype.slice.call(
            document.querySelectorAll('[data-lightbox-trigger][data-gallery="' + galleryName + '"]')
          )
        : [trigger];
      activeGroupIndex = Math.max(0, activeGroupItems.indexOf(trigger));
      activeLightboxTrigger = trigger;

      lightbox.hidden = false;
      document.body.classList.add("modal-open");
      renderLightboxContent(trigger);
      closeBtn.focus();
    }

    function closeLightbox() {
      clearLightboxPairTimer();
      lightboxRenderToken += 1;
      if (stageEl) {
        stageEl.onmouseenter = null;
        stageEl.onmouseleave = null;
        const playingVideo = stageEl.querySelector("video");
        if (playingVideo && typeof playingVideo.pause === "function") {
          playingVideo.pause();
        }
      }
      lightbox.hidden = true;
      document.body.classList.remove("modal-open");
      activeLightboxTrigger = null;
      if (lastFocused && typeof lastFocused.focus === "function") {
        lastFocused.focus();
      }
    }

    function stepLightbox(delta) {
      if (activeGroupItems.length <= 1) {
        return;
      }
      activeGroupIndex = (activeGroupIndex + delta + activeGroupItems.length) % activeGroupItems.length;
      activeLightboxTrigger = activeGroupItems[activeGroupIndex];
      renderLightboxContent(activeLightboxTrigger);
    }

    document.querySelectorAll("[data-lightbox-trigger]").forEach(function (trigger) {
      trigger.addEventListener("click", function () {
        openLightbox(trigger);
      });

      trigger.addEventListener("keydown", function (event) {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          openLightbox(trigger);
        }
      });
    });

    lightbox.querySelectorAll("[data-lightbox-close]").forEach(function (el) {
      el.addEventListener("click", closeLightbox);
    });

    if (prevBtn) {
      prevBtn.addEventListener("click", function () {
        stepLightbox(-1);
      });
    }

    if (nextBtn) {
      nextBtn.addEventListener("click", function () {
        stepLightbox(1);
      });
    }

    document.addEventListener("keydown", function (event) {
      if (lightbox.hidden) {
        return;
      }
      if (event.key === "Escape") {
        closeLightbox();
      } else if (event.key === "ArrowLeft") {
        stepLightbox(-1);
      } else if (event.key === "ArrowRight") {
        stepLightbox(1);
      }
    });
  }

  /* ==================== BOOTSTRAP ==================== */
  document.addEventListener("DOMContentLoaded", function () {
    initLanguageSwitcher();
    initMobileMenu();
    initScrollReveal();
    const activateHeroTab = wireTabGroup("data-hero-tab", "data-hero-panel");
    if (typeof activateHeroTab === "function") {
      activateHeroTab(detectDefaultHeroTab());
    }
    initCopyButtons();
    initCrispAsciiGallery();
    initLightbox();
  });
})();
