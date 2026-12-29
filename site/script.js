(function () {
  "use strict";

  const RELEASE_BASE = "https://github.com/LeoSousa155/Caderno-Digital/releases/latest/download/";

  // Os nomes dos ficheiros têm de coincidir com os assets publicados pelo release.yml.
  const DOWNLOADS = Object.freeze({
    windows: Object.freeze({
      name: "Windows",
      label: "Descarregar para Windows",
      meta: "Instalador .msi · x64",
      fileName: "CadernoDigital-windows-x86_64.msi"
    }),
    macos: Object.freeze({
      name: "macOS",
      label: "Descarregar para macOS",
      meta: "Apple Silicon · .pkg",
      fileName: "CadernoDigital-macos-arm64.pkg"
    }),
    linux: Object.freeze({
      name: "Linux",
      label: "Descarregar para Linux",
      meta: "Debian/Ubuntu · .deb x64",
      fileName: "CadernoDigital-linux-x86_64.deb"
    })
  });

  function normalize(value) {
    return typeof value === "string" ? value.toLowerCase() : "";
  }

  /**
   * Deteta apenas o sistema operativo. A arquitetura nunca é inferida aqui:
   * o browser não a consegue indicar com fiabilidade.
   *
   * @returns {"windows"|"macos"|"linux"|null}
   */
  function detectOS(env) {
    const source = env || {};
    const uaDataPlatform = normalize(source.userAgentDataPlatform);
    const platform = normalize(source.platform);
    const userAgent = normalize(source.userAgent);
    const maxTouchPoints = Number(source.maxTouchPoints) || 0;
    const tokens = `${uaDataPlatform} ${platform} ${userAgent}`.trim();

    if (!tokens) return null;

    // Telemóveis, tablets e ChromeOS não devem receber um destaque de desktop.
    if (/android|iphone|ipad|ipod|crios|fxios|\bios\b|chrome os|\bcros\b/.test(tokens)) {
      return null;
    }

    if (/windows phone/.test(tokens)) {
      return null;
    }

    const appleDesktop =
      uaDataPlatform === "macos" ||
      /macintel|macppc|macintosh|mac os x/.test(`${platform} ${userAgent}`);

    if (appleDesktop) {
      // iPadOS pode apresentar-se como Macintosh; o número de pontos de toque denuncia-o.
      return maxTouchPoints > 1 ? null : "macos";
    }

    if (uaDataPlatform === "windows" || /win32|win64|windows nt|windows/.test(`${platform} ${userAgent}`)) {
      return "windows";
    }

    if (uaDataPlatform === "linux" || /linux|x11/.test(`${platform} ${userAgent}`)) {
      return "linux";
    }

    return null;
  }

  function resolveDownload(os) {
    if (!os || !Object.prototype.hasOwnProperty.call(DOWNLOADS, os)) {
      return null;
    }

    const item = DOWNLOADS[os];
    return {
      os,
      name: item.name,
      label: item.label,
      meta: item.meta,
      href: RELEASE_BASE + item.fileName
    };
  }

  /**
   * Atualiza o botão principal, o cartão destacado e a mensagem de estado.
   * Nunca esconde alternativas nem faz redirecionamentos automáticos.
   */
  function applyDetection(doc, os) {
    if (!doc) return false;

    const note = doc.getElementById("os-note");
    const noteText = doc.querySelector("[data-os-note-text]");
    const cta = doc.getElementById("hero-download");
    const ctaLabel = doc.querySelector("[data-cta-label]");
    const ctaMeta = doc.querySelector("[data-cta-meta]");
    const info = resolveDownload(os);
    const cards = doc.querySelectorAll(".os-card");

    Array.prototype.forEach.call(cards, function (card) {
      const active = Boolean(info) && card.getAttribute("data-os") === info.os;
      const badge = card.querySelector("[data-detected-badge]");

      if (active) {
        card.setAttribute("data-detected", "true");
      } else {
        card.removeAttribute("data-detected");
      }

      if (badge) {
        badge.hidden = !active;
      }
    });

    if (!info) {
      if (note) note.setAttribute("data-state", "unknown");
      if (noteText) {
        noteText.textContent = "Não conseguimos identificar o teu sistema. Escolhe uma opção na secção de download.";
      }
      return false;
    }

    if (cta) cta.setAttribute("href", info.href);
    if (ctaLabel) ctaLabel.textContent = info.label;
    if (ctaMeta) ctaMeta.textContent = info.meta;
    if (note) note.setAttribute("data-state", "detected");
    if (noteText) {
      noteText.textContent = `Detetámos ${info.name} neste computador. Podes escolher outro sistema na secção de download.`;
    }

    return true;
  }

  function init() {
    if (typeof navigator === "undefined" || typeof document === "undefined") {
      return false;
    }

    const userAgentData = navigator.userAgentData || {};
    const os = detectOS({
      userAgentDataPlatform: userAgentData.platform,
      platform: navigator.platform,
      userAgent: navigator.userAgent,
      maxTouchPoints: navigator.maxTouchPoints
    });

    return applyDetection(document, os);
  }

  const api = { detectOS, resolveDownload, applyDetection, init, RELEASE_BASE };

  if (typeof module === "object" && module.exports) {
    module.exports = api;
  }

  if (typeof document !== "undefined") {
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", init, { once: true });
    } else {
      init();
    }
  }
})();
