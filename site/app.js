// Zenfy download page: finds the newest GitHub release, points every button at
// its files and picks the right one for this device. Without JavaScript, or if
// the GitHub API is unreachable, the links fall back to the releases page.
"use strict";

const REPO = "devMathiuX/Zenfy";
const RELEASES = `https://github.com/${REPO}/releases/latest`;

const TEXT = {
  es: {
    navDownloads: "Descargas",
    heroTitle: "Envía archivos.<br /><em>Sin estrés.</em>",
    heroLead: "Archivos, carpetas y texto entre tus dispositivos de la misma Wi-Fi. Sin cuenta, sin nube, sin cables.",
    download: "Descargar",
    downloadFor: "Descargar para {os}",
    otherPlatforms: "Otras plataformas",
    loading: "Buscando la última versión…",
    releaseLine: "Versión {version} · {date}",
    releaseLineSize: "Versión {version} · {size} · {date}",
    noRelease: "Todavía no hay una versión publicada. Vuelve pronto.",
    apiError: "No se pudo consultar la última versión. Los enlaces abren la página de versiones.",
    iosSoon: "En iPhone se instala desde tu computadora con Sideloadly o AltStore.",
    iosButton: "Instrucciones para iPhone",
    iosReq: "iOS 15 o superior · instalación manual",
    iosIpa: "IPA sin firmar (.ipa)",
    iosHow: "Instálalo desde tu computadora con Sideloadly o AltStore y tu Apple ID. Con una cuenta gratis hay que reinstalar cada 7 días.",
    madeBy: "Hecho por",
    featuresTitle: "Por qué Zenfy",
    f1Title: "Sin cuenta ni nube",
    f1Body: "Los archivos van directo de un dispositivo al otro por tu red local. Nada pasa por internet.",
    f2Title: "Cifrado de punta a punta",
    f2Body: "Cada envío viaja cifrado. La primera vez comparas un código corto y listo: ese dispositivo queda de confianza.",
    f3Title: "Rápido de verdad",
    f3Body: "Usa toda la velocidad de tu Wi-Fi, retoma envíos cortados y aguanta miles de archivos pequeños.",
    f4Title: "En todos tus equipos",
    f4Body: "Windows, macOS, Linux y Android. Abre Zenfy en ambos y los dispositivos se encuentran solos.",
    capOffer: "Tú decides qué recibir.",
    capPairing: "Compara el código una vez. Después, todo fluye.",
    shotNearby: "Zenfy buscando dispositivos cercanos",
    shotOffer: "Pedido de envío entrante",
    shotPairing: "Comparación de códigos",
    downloadsTitle: "Descargas",
    winReq: "Windows 10 y 11 (64 bits)",
    winExe: "Instalador (.exe)",
    macReq: "Apple Silicon e Intel",
    macDmg: "Imagen de disco (.dmg)",
    linuxReq: "x86_64",
    androidReq: "Android 8 o superior",
    androidArm64: "APK (la mayoría de teléfonos)",
    androidArm: "APK (teléfonos antiguos de 32 bits)",
    autoUpdate: "Una vez instalado, Zenfy te avisa cuando hay una versión nueva y se actualiza solo.",
    allReleases: "Todas las versiones y notas",
    footer: "Zenfy es software libre (Apache-2.0 o MIT).",
    title: "Zenfy · Envía archivos a dispositivos cercanos",
  },
  en: {
    navDownloads: "Downloads",
    heroTitle: "Send files.<br /><em>Stay zen.</em>",
    heroLead: "Files, folders and text between your devices on the same Wi-Fi. No account, no cloud, no cables.",
    download: "Download",
    downloadFor: "Download for {os}",
    otherPlatforms: "Other platforms",
    loading: "Looking for the latest version…",
    releaseLine: "Version {version} · {date}",
    releaseLineSize: "Version {version} · {size} · {date}",
    noRelease: "No version has been published yet. Check back soon.",
    apiError: "Couldn't look up the latest version. Links open the releases page.",
    iosSoon: "On iPhone, install it from your computer with Sideloadly or AltStore.",
    iosButton: "iPhone instructions",
    iosReq: "iOS 15 or later · manual install",
    iosIpa: "Unsigned IPA (.ipa)",
    iosHow: "Install it from your computer with Sideloadly or AltStore and your Apple ID. With a free account, reinstall every 7 days.",
    madeBy: "Made by",
    featuresTitle: "Why Zenfy",
    f1Title: "No account, no cloud",
    f1Body: "Files go straight from one device to the other over your local network. Nothing goes through the internet.",
    f2Title: "Encrypted end to end",
    f2Body: "Every transfer is encrypted. The first time, you compare a short code, and that device is trusted.",
    f3Title: "Truly fast",
    f3Body: "Uses your Wi-Fi's full speed, resumes cut transfers and handles thousands of small files.",
    f4Title: "On all your devices",
    f4Body: "Windows, macOS, Linux and Android. Open Zenfy on both and the devices find each other.",
    capOffer: "You decide what to receive.",
    capPairing: "Compare the code once. Then everything flows.",
    shotNearby: "Zenfy looking for nearby devices",
    shotOffer: "Incoming transfer request",
    shotPairing: "Comparing codes",
    downloadsTitle: "Downloads",
    winReq: "Windows 10 and 11 (64-bit)",
    winExe: "Installer (.exe)",
    macReq: "Apple Silicon and Intel",
    macDmg: "Disk image (.dmg)",
    linuxReq: "x86_64",
    androidReq: "Android 8 or later",
    androidArm64: "APK (most phones)",
    androidArm: "APK (older 32-bit phones)",
    autoUpdate: "Once installed, Zenfy tells you when a new version is out and updates itself.",
    allReleases: "All versions and release notes",
    footer: "Zenfy is free software (Apache-2.0 or MIT).",
    title: "Zenfy · Send files to nearby devices",
  },
};

// Which release file each link wants. Signatures and updater archives are skipped.
const ASSETS = {
  "win-exe": /_x64-setup\.exe$/i,
  "win-msi": /\.msi$/i,
  "mac-dmg": /\.dmg$/i,
  "linux-appimage": /\.AppImage$/,
  "linux-deb": /\.deb$/i,
  "linux-rpm": /\.rpm$/i,
  "android-arm64": /android-arm64\.apk$/i,
  "android-arm": /android-arm\.apk$/i,
  "ios-ipa": /ios-unsigned\.ipa$/i,
};

// The main button per system.
const PRIMARY = {
  windows: { os: "Windows", asset: "win-exe" },
  mac: { os: "macOS", asset: "mac-dmg" },
  linux: { os: "Linux", asset: "linux-appimage" },
  android: { os: "Android", asset: "android-arm64" },
};

let lang = pickLang();
let release = null; // { version, date, files: { key: {url, size} } }
let status = "loading"; // loading | ready | none | error

function pickLang() {
  const saved = localStorage.getItem("zenfy-lang");
  if (saved === "es" || saved === "en") return saved;
  for (const l of navigator.languages || [navigator.language || "en"]) {
    const base = l.toLowerCase().split("-")[0];
    if (base === "es" || base === "en") return base;
  }
  return "en";
}

function detectOS() {
  const ua = navigator.userAgent;
  if (/android/i.test(ua)) return "android";
  if (/iphone|ipad|ipod/i.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1)) return "ios";
  if (/windows/i.test(ua)) return "windows";
  if (/mac os x|macintosh/i.test(ua)) return "mac";
  if (/linux|x11|cros/i.test(ua)) return "linux";
  return null;
}

function t(key, vars = {}) {
  return (TEXT[lang][key] ?? key).replace(/\{(\w+)\}/g, (m, k) => (k in vars ? vars[k] : m));
}

function formatSize(bytes) {
  return `${(bytes / 1048576).toFixed(1)} MB`;
}

function formatDate(iso) {
  return new Date(iso).toLocaleDateString(lang, { year: "numeric", month: "long", day: "numeric" });
}

function render() {
  document.documentElement.lang = lang;
  document.title = t("title");
  for (const el of document.querySelectorAll("[data-i18n]")) {
    const key = el.dataset.i18n;
    if (key === "heroTitle") el.innerHTML = t(key); // our own markup only
    else el.textContent = t(key);
  }
  for (const el of document.querySelectorAll("[data-i18n-alt]")) el.alt = t(el.dataset.i18nAlt);
  document.getElementById("lang").textContent = lang === "es" ? "EN" : "ES";

  // Every platform link.
  for (const a of document.querySelectorAll("[data-asset]")) {
    const file = release?.files[a.dataset.asset];
    a.href = file ? file.url : RELEASES;
    a.toggleAttribute("download", Boolean(file));
    a.closest("li").hidden = status === "ready" && !file;
  }

  // The main button and the line under it.
  const os = detectOS();
  const pick = PRIMARY[os];
  const primary = document.getElementById("primary");
  const label = document.getElementById("primary-label");
  const line = document.getElementById("release-line");
  const file = pick && release?.files[pick.asset];
  label.textContent = os === "ios" ? t("iosButton") : pick ? t("downloadFor", { os: pick.os }) : t("download");
  primary.href = file ? file.url : pick ? RELEASES : "#descargas";
  primary.toggleAttribute("download", Boolean(file));

  let text;
  if (os === "ios") text = t("iosSoon");
  else if (status === "loading") text = t("loading");
  else if (status === "none") text = t("noRelease");
  else if (status === "error") text = t("apiError");
  else if (file) text = t("releaseLineSize", { version: release.version, size: formatSize(file.size), date: formatDate(release.date) });
  else text = t("releaseLine", { version: release.version, date: formatDate(release.date) });
  line.textContent = text;
  document.getElementById("dl-version").textContent =
    status === "ready" ? t("releaseLine", { version: release.version, date: formatDate(release.date) }) : "";

  // Put this device's platform first.
  for (const card of document.querySelectorAll("[data-os]")) card.classList.toggle("mine", card.dataset.os === os);
}

async function loadRelease() {
  try {
    const res = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`, {
      headers: { Accept: "application/vnd.github+json" },
    });
    if (res.status === 404) {
      status = "none";
      return;
    }
    if (!res.ok) throw new Error(String(res.status));
    const r = await res.json();
    const files = {};
    for (const [key, re] of Object.entries(ASSETS)) {
      const a = r.assets.find((x) => re.test(x.name));
      if (a) files[key] = { url: a.browser_download_url, size: a.size };
    }
    release = { version: r.tag_name.replace(/^v/i, ""), date: r.published_at, files };
    status = "ready";
  } catch {
    status = "error";
  }
}

document.getElementById("lang").addEventListener("click", () => {
  lang = lang === "es" ? "en" : "es";
  localStorage.setItem("zenfy-lang", lang);
  render();
});

render();
loadRelease().then(render);
