/* ==========================================================================
   azcii Landing Page — Interactive Controller
   - Bilingual EN / ES auto-detection + localStorage persistence
   - Hero quick-start tabs & clipboard copy with file:// fallback
   - Subtle stop-motion hero ASCII frame ticker (respects reduced motion)
   - Stepped scroll reveals with anchor-jump & passive scroll coverage
   - Monochrome lightbox modal supporting placeholder slots and real media
   ========================================================================== */

(function () {
  "use strict";

  const LANG_STORAGE_KEY = "azcii_lang";

  const I18N = {
    en: {
      "meta.title": "azcii — Terminal ASCII Camera",
      "meta.description":
        "Terminal webcam in live ASCII art. Capture photos, record MP4/cast videos, and replay inside your shell.",

      "nav.skip": "Skip to content",
      "nav.primaryAria": "Primary navigation",
      "nav.homeAria": "azcii home",
      "nav.about": "About",
      "nav.devices": "Devices",
      "nav.install": "Install",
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

      "hero.kicker": "TERMINAL CAMERA // RUST v0.1.0",
      "hero.titleLine1": "Webcam",
      "hero.titleSerif": "in live",
      "hero.titleLine2": "ASCII.",
      "hero.subtitle": "Photos, videos, and playback inside your terminal.",
      "hero.quickLabel": "Quick install",
      "hero.tabHomebrew": "Homebrew",
      "hero.tabNpm": "npm",
      "hero.tabPowerShell": "PowerShell",
      "hero.tabScoop": "Scoop",
      "hero.tabCargo": "Cargo",
      "hero.tabSource": "Source",
      "hero.releasesLink": "Releases",
      "hero.installLabel": "INSTALL",
      "hero.runLabel": "RUN",
      "hero.ctaGallery": "Galleries",
      "hero.ctaInstall": "Install Guide",
      "hero.hudRec": "REC",
      "hero.hudFps": "06 FPS",
      "hero.hudMinTerm": "40x15 MIN",
      "hero.hudRatio": "2:1 ASPECT",

      "about.eyebrow": "01 // AZCII",
      "about.title": "Terminal darkroom",
      "about.titleAccent": "camera.",
      "about.sub": "Live ASCII webcam in Rust. Zero external players.",
      "about.f1Tag": "LIVE FEED",
      "about.f1Title": "ASCII Webcam",
      "about.f1Cap": "Mirrored · Truecolor · 256-color",
      "about.f2Tag": "TIMER",
      "about.f2Title": "Self-Timer",
      "about.f2Cap": "Hands-free photo & video",
      "about.f3Tag": "EXPORT",
      "about.f3Title": "Multi-Format",
      "about.f3Cap": "H.264 1080p · Background save",
      "about.f4Tag": "PLAYER",
      "about.f4Title": "Built-in Viewer",
      "about.f4Cap": "Replay without asciinema",

      "devices.eyebrow": "02 // DEVICES",
      "devices.title": "Native on",
      "devices.titleAccent": "every OS.",
      "devices.linuxCap": "V4L2 · Native binary",
      "devices.macCap": "AVFoundation · Apple & Intel",
      "devices.winCap": "MSMF · azcii.exe",
      "devices.specTerm": "40×15 MIN TERMINAL",
      "devices.specCam": "ANY WEBCAM",
      "devices.specBin": "RUST BINARY",
      "devices.specLic": "MIT LICENSE",

      "install.eyebrow": "03 // INSTALL",
      "install.title": "Setup in",
      "install.titleAccent": "seconds.",
      "install.videoTitle": "Install Tutorial",
      "install.videoSub": "Linux · macOS · Windows",
      "install.videoAria": "Preview install tutorial video",
      "install.tabsAria": "Install methods",
      "install.tabHomebrew": "Homebrew",
      "install.tabNpm": "npm",
      "install.tabPowerShell": "PowerShell",
      "install.tabScoop": "Scoop",
      "install.tabReleases": "Releases",
      "install.tabCargo": "Cargo",
      "install.tabSource": "Source",
      "install.releasesCta": "Download Binary",
      "install.linuxNote": "LINUX SOURCE DEPS",

      "workflow.eyebrow": "04 // WORKFLOW",
      "workflow.title": "Launch to",
      "workflow.titleAccent": "replay.",
      "workflow.videoTitle": "Usage Walkthrough",
      "workflow.videoSub": "Run · Frame · Shoot · Replay",
      "workflow.videoAria": "Preview workflow video",
      "workflow.s1Title": "Run",
      "workflow.s1Cap": "$ azcii",
      "workflow.s2Title": "Frame",
      "workflow.s2Cap": "Timer & Color",
      "workflow.s3Title": "Shoot",
      "workflow.s3Cap": "Photo or Video",
      "workflow.s4Title": "Replay",
      "workflow.s4Cap": "Open [/] [>] [=]",
      "workflow.keyMode": "Mode",
      "workflow.keyCapture": "Capture",
      "workflow.keyPlay": "Play / Pause",
      "workflow.keyQuit": "Quit",

      "videos.eyebrow": "05 // VIDEOS",
      "videos.title": "Motion in",
      "videos.titleAccent": "ASCII.",
      "videos.v1Title": "Live Capture",
      "videos.v2Title": "Truecolor vs Mono",
      "videos.v3Title": "Self-Timer Clip",
      "videos.v4Title": "Cast Playback",
      "videos.openAria": "Open video preview",
      "videos.slotBadge": "16:9 Video Capture",

      "photos.eyebrow": "06 // PHOTOS",
      "photos.title": "Still",
      "photos.titleAccent": "contact sheet.",
      "photos.p1Title": "Mono Portrait",
      "photos.p2Title": "Truecolor Frame",
      "photos.p3Title": "Plain Text",
      "photos.p4Title": "256-Color Study",
      "photos.p5Title": "5s Snapshot",
      "photos.p6Title": "File Browser",
      "photos.openAria": "Open photo preview",
      "photos.slotBadge": "4:3 Still Frame",

      "lightbox.closeAria": "Close preview",
      "lightbox.prevAria": "Previous",
      "lightbox.nextAria": "Next",
      "lightbox.placeholderBadge": "MEDIA SLOT",
      "lightbox.placeholderVideoHint":
        "Set data-media-src=\"media/clip.mp4\" on this card or insert a <video> tag.",
      "lightbox.placeholderPhotoHint":
        "Set data-media-src=\"media/photo.png\" on this card or insert an <img> tag.",

      "footer.releases": "Releases",
      "footer.license": "MIT · Rust"
    },

    es: {
      "meta.title": "azcii — Cámara ASCII de Terminal",
      "meta.description":
        "Webcam en arte ASCII en vivo desde tu terminal. Captura fotos, graba MP4/cast y reproduce en consola.",

      "nav.skip": "Ir al contenido",
      "nav.primaryAria": "Navegación principal",
      "nav.homeAria": "Inicio de azcii",
      "nav.about": "Acerca",
      "nav.devices": "Sistemas",
      "nav.install": "Instalar",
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

      "hero.kicker": "CÁMARA TERMINAL // RUST v0.1.0",
      "hero.titleLine1": "Webcam",
      "hero.titleSerif": "en vivo",
      "hero.titleLine2": "en ASCII.",
      "hero.subtitle": "Fotos, videos y reproducción dentro de tu terminal.",
      "hero.quickLabel": "Instalación rápida",
      "hero.tabHomebrew": "Homebrew",
      "hero.tabNpm": "npm",
      "hero.tabPowerShell": "PowerShell",
      "hero.tabScoop": "Scoop",
      "hero.tabCargo": "Cargo",
      "hero.tabSource": "Código",
      "hero.releasesLink": "Releases",
      "hero.installLabel": "INSTALAR",
      "hero.runLabel": "USAR",
      "hero.ctaGallery": "Galerías",
      "hero.ctaInstall": "Guía de Instalación",
      "hero.hudRec": "REC",
      "hero.hudFps": "06 FPS",
      "hero.hudMinTerm": "40x15 MÍN",
      "hero.hudRatio": "ASPECTO 2:1",

      "about.eyebrow": "01 // AZCII",
      "about.title": "Cámara oscura",
      "about.titleAccent": "en consola.",
      "about.sub": "Webcam ASCII en vivo con Rust. Sin reproductores externos.",
      "about.f1Tag": "EN VIVO",
      "about.f1Title": "Webcam ASCII",
      "about.f1Cap": "Espejo · Truecolor · 256 colores",
      "about.f2Tag": "TEMPORIZADOR",
      "about.f2Title": "Cuenta Regresiva",
      "about.f2Cap": "Foto y video manos libres",
      "about.f3Tag": "EXPORTAR",
      "about.f3Title": "Multiformato",
      "about.f3Cap": "H.264 1080p · Guardado en hilo",
      "about.f4Tag": "REPRODUCTOR",
      "about.f4Title": "Visor Nativo",
      "about.f4Cap": "Reproduce sin asciinema",

      "devices.eyebrow": "02 // SISTEMAS",
      "devices.title": "Nativo en",
      "devices.titleAccent": "cada OS.",
      "devices.linuxCap": "V4L2 · Binario nativo",
      "devices.macCap": "AVFoundation · Apple e Intel",
      "devices.winCap": "MSMF · azcii.exe",
      "devices.specTerm": "TERMINAL 40×15 MÍN",
      "devices.specCam": "CUALQUIER WEBCAM",
      "devices.specBin": "BINARIO RUST",
      "devices.specLic": "LICENCIA MIT",

      "install.eyebrow": "03 // INSTALAR",
      "install.title": "Listo en",
      "install.titleAccent": "segundos.",
      "install.videoTitle": "Tutorial de Instalación",
      "install.videoSub": "Linux · macOS · Windows",
      "install.videoAria": "Ver espacio del tutorial de instalación",
      "install.tabsAria": "Métodos de instalación",
      "install.tabHomebrew": "Homebrew",
      "install.tabNpm": "npm",
      "install.tabPowerShell": "PowerShell",
      "install.tabScoop": "Scoop",
      "install.tabReleases": "Releases",
      "install.tabCargo": "Cargo",
      "install.tabSource": "Código",
      "install.releasesCta": "Descargar Binario",
      "install.linuxNote": "DEPS LINUX (CÓDIGO)",

      "workflow.eyebrow": "04 // FLUJO",
      "workflow.title": "De ejecutar a",
      "workflow.titleAccent": "reproducir.",
      "workflow.videoTitle": "Demostración de Uso",
      "workflow.videoSub": "Ejecuta · Encuadra · Captura · Reproduce",
      "workflow.videoAria": "Ver espacio del video de flujo",
      "workflow.s1Title": "Ejecuta",
      "workflow.s1Cap": "$ azcii",
      "workflow.s2Title": "Encuadra",
      "workflow.s2Cap": "Timer y Color",
      "workflow.s3Title": "Captura",
      "workflow.s3Cap": "Foto o Video",
      "workflow.s4Title": "Reproduce",
      "workflow.s4Cap": "Abrir [/] [>] [=]",
      "workflow.keyMode": "Modo",
      "workflow.keyCapture": "Capturar",
      "workflow.keyPlay": "Pausa / Play",
      "workflow.keyQuit": "Salir",

      "videos.eyebrow": "05 // VIDEOS",
      "videos.title": "Movimiento en",
      "videos.titleAccent": "ASCII.",
      "videos.v1Title": "Captura en Vivo",
      "videos.v2Title": "Truecolor vs Mono",
      "videos.v3Title": "Clip con Timer",
      "videos.v4Title": "Reproducción Cast",
      "videos.openAria": "Abrir vista previa del video",
      "videos.slotBadge": "Video 16:9",

      "photos.eyebrow": "06 // FOTOS",
      "photos.title": "Hoja de",
      "photos.titleAccent": "contacto.",
      "photos.p1Title": "Retrato Mono",
      "photos.p2Title": "Cuadro Truecolor",
      "photos.p3Title": "Texto Plano",
      "photos.p4Title": "Estudio 256 Colores",
      "photos.p5Title": "Captura 5s",
      "photos.p6Title": "Explorador",
      "photos.openAria": "Abrir vista previa de la foto",
      "photos.slotBadge": "Cuadro Fijo 4:3",

      "lightbox.closeAria": "Cerrar vista previa",
      "lightbox.prevAria": "Anterior",
      "lightbox.nextAria": "Siguiente",
      "lightbox.placeholderBadge": "ESPACIO MULTIMEDIA",
      "lightbox.placeholderVideoHint":
        "Asigna data-media-src=\"media/clip.mp4\" en esta tarjeta o inserta una etiqueta <video>.",
      "lightbox.placeholderPhotoHint":
        "Asigna data-media-src=\"media/foto.png\" en esta tarjeta o inserta una etiqueta <img>.",

      "footer.releases": "Releases",
      "footer.license": "MIT · Rust"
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

  /* ==================== STOP-MOTION HERO TICKER ==================== */
  function initHeroStopMotion() {
    const feedEl = document.getElementById("hero-ascii-feed");
    const counterEl = document.getElementById("hero-frame-counter");
    if (!feedEl || !counterEl) {
      return;
    }

    const frames = [
      " .::++++++++::.\n:++==------==++:\n+=-  [AZCII] -=+\n+=-  ::##::  -=+\n:++==------==++:\n '::++++++++::'",
      " .::========::.\n:==++------++==:\n=+-  [AZCII] -+=\n=+-  ..@@..  -+=\n:==++------++==:\n '::========::'",
      " .::########::.\n:##==------==##:\n#=-  [AZCII] -=#\n#=-  ::++::  -=#\n:##==------==##:\n '::########::'",
      " .::--------::.\n:--++======++--:\n-+=  [AZCII] =+-\n-+=  ::##::  =+-\n:--++======++--:\n '::--------::'"
    ];

    const reducedMotion = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (reducedMotion) {
      feedEl.textContent = frames[0];
      counterEl.textContent = "FRM 01 / 04";
      return;
    }

    let frameIndex = 0;
    window.setInterval(function () {
      frameIndex = (frameIndex + 1) % frames.length;
      feedEl.textContent = frames[frameIndex];
      counterEl.textContent = "FRM 0" + (frameIndex + 1) + " / 0" + frames.length;
    }, 680);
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
      return;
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

  /* ==================== MONOCHROME LIGHTBOX MODAL ==================== */
  let activeLightboxTrigger = null;
  let activeGroupItems = [];
  let activeGroupIndex = 0;

  function resolveTriggerMedia(trigger) {
    const mediaType = trigger.getAttribute("data-media-type") || "photo";
    const explicitSrc = (trigger.getAttribute("data-media-src") || "").trim();

    if (explicitSrc) {
      return { type: mediaType, src: explicitSrc };
    }

    const childVideo = trigger.querySelector("video");
    if (childVideo) {
      const videoSrc = childVideo.getAttribute("src") || (childVideo.querySelector("source") && childVideo.querySelector("source").getAttribute("src")) || "";
      if (videoSrc.trim()) {
        return { type: "video", src: videoSrc.trim() };
      }
    }

    const childImg = trigger.querySelector("img");
    if (childImg) {
      const imgSrc = childImg.getAttribute("src") || "";
      if (imgSrc.trim()) {
        return { type: "photo", src: imgSrc.trim() };
      }
    }

    return { type: mediaType, src: "" };
  }

  function renderLightboxContent(trigger) {
    const slotIdEl = document.getElementById("lightbox-slot-id");
    const formatEl = document.getElementById("lightbox-format");
    const metaEl = document.getElementById("lightbox-meta");
    const stageEl = document.getElementById("lightbox-stage");
    const titleEl = document.getElementById("lightbox-title");
    const captionEl = document.getElementById("lightbox-caption");
    const prevBtn = document.getElementById("lightbox-prev");
    const nextBtn = document.getElementById("lightbox-next");

    if (!stageEl || !titleEl || !captionEl) {
      return;
    }

    const slotId = trigger.getAttribute("data-slot-id") || "";
    const format = trigger.getAttribute("data-format") || "";
    const meta = trigger.getAttribute("data-meta") || "";
    const titleKey = trigger.getAttribute("data-title-key") || "";
    const captionKey = trigger.getAttribute("data-caption-key") || "";
    const titleText = titleKey ? t(titleKey) : slotId;
    const captionText = captionKey ? t(captionKey) : "";

    if (slotIdEl) slotIdEl.textContent = slotId;
    if (formatEl) formatEl.textContent = format;
    if (metaEl) metaEl.textContent = meta;
    titleEl.textContent = titleText;
    captionEl.textContent = captionText;

    while (stageEl.firstChild) {
      stageEl.removeChild(stageEl.firstChild);
    }

    const resolved = resolveTriggerMedia(trigger);

    if (resolved.src && resolved.type === "video") {
      const video = document.createElement("video");
      video.src = resolved.src;
      video.controls = true;
      video.playsInline = true;
      video.autoplay = true;
      stageEl.appendChild(video);
    } else if (resolved.src && resolved.type === "photo") {
      const img = document.createElement("img");
      img.src = resolved.src;
      img.alt = titleText;
      stageEl.appendChild(img);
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
          : "+----------------------------+\n|  [+]  AZCII STILL FRAME    |\n|       4:3 · CONTACT SHEET  |\n+----------------------------+";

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

      renderLightboxContent(trigger);
      lightbox.hidden = false;
      document.body.classList.add("modal-open");
      closeBtn.focus();
    }

    function closeLightbox() {
      if (stageEl) {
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
    initHeroStopMotion();
    initScrollReveal();
    wireTabGroup("data-hero-tab", "data-hero-panel");
    wireTabGroup("data-install-tab", "data-install-panel");
    initCopyButtons();
    initLightbox();
  });
})();
