const api = typeof browser !== "undefined" ? browser : chrome;

const PORT_KEY = "lotusBridgePort";
const PORT_DEFAULT = 8460;
const PORT_SPAN = 10;

const CATCH_KEY = "lotusAutoCatch";
const SKIP_DOMAINS_KEY = "lotusSkipDomains";
const SKIP_EXTS_KEY = "lotusSkipExts";

const MEDIA_SITES = [
  "https://www.youtube.com/",
  "https://youtube.com/",
  "https://m.youtube.com/",
  "https://music.youtube.com/",
  "https://youtube-nocookie.com/",
  "https://youtu.be/",
  "https://vimeo.com/"
];

function isMediaSite(url) {
  const lower = String(url || "").trim().toLowerCase();
  return MEDIA_SITES.some((site) => lower.startsWith(site));
}

async function startPort() {
  try {
    const stored = await api.storage.local.get(PORT_KEY);
    const port = Number(stored && stored[PORT_KEY]);
    if (Number.isInteger(port) && port >= 1024 && port <= 65535) return port;
  } catch (err) {}
  return PORT_DEFAULT;
}

function retryable(message) {
  const error = new Error(message);
  error.retry = true;
  return error;
}

async function postAdd(port, body) {
  let response;
  try {
    response = await fetch("http://127.0.0.1:" + port + "/add", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body)
    });
  } catch (err) {
    throw retryable("port " + port + " is closed");
  }
  let data = {};
  try {
    data = await response.json();
  } catch (err) {}
  if (response.ok && data.ok === true) return;
  const error = new Error(data.error || "HTTP " + response.status);
  error.retry = response.status === 404;
  throw error;
}

async function sendToLotus(url, filename, quality) {
  const body = { url: url, filename: filename || null };
  if (quality) body.quality = quality;
  const start = await startPort();
  let last = null;
  for (let offset = 0; offset < PORT_SPAN; offset += 1) {
    const port = start + offset;
    if (port > 65535) break;
    try {
      await postAdd(port, body);
      if (port !== start) await api.storage.local.set({ [PORT_KEY]: port });
      return port;
    } catch (err) {
      last = err;
      if (err.retry !== true) throw err;
    }
  }
  throw last || new Error("no bridge port answered");
}

function defaultQuality(url) {
  return isMediaSite(url) ? "720p" : null;
}

function parseList(text) {
  return String(text || "")
    .split(/[\s,;]+/)
    .map((entry) => entry.trim().toLowerCase())
    .filter(Boolean);
}

function parseExts(text) {
  return parseList(text)
    .map((entry) => entry.replace(/^\./, ""))
    .filter(Boolean);
}

function hostnameOf(url) {
  try {
    return new URL(url).hostname.toLowerCase();
  } catch (err) {
    return "";
  }
}

function domainMatches(host, patterns) {
  return patterns.some((pattern) => {
    const clean = pattern.replace(/^\*\./, "").replace(/^\./, "");
    if (!clean) return false;
    return host === clean || host.endsWith("." + clean);
  });
}

function extensionOf(name, url) {
  let source = String(name || "");
  if (!source) {
    try {
      source = new URL(url).pathname;
    } catch (err) {
      source = "";
    }
  }
  const last = source.split(/[\\/]/).pop() || "";
  const dot = last.lastIndexOf(".");
  return dot > 0 ? last.slice(dot + 1).toLowerCase() : "";
}

function filenameFor(item) {
  if (item.suggestedFilename) return item.suggestedFilename;
  if (item.filename) {
    const base = item.filename.split(/[\\/]/).pop();
    if (base && /\.[a-z0-9]{2,5}$/i.test(base)) return base;
  }
  try {
    const path = new URL(item.url).pathname;
    const last = path.split("/").filter(Boolean).pop() || "";
    if (!/\.[a-z0-9]{2,5}$/i.test(last)) return null;
    try {
      return decodeURIComponent(last);
    } catch (err) {
      return last;
    }
  } catch (err) {
    return null;
  }
}

function isSkipped(item, settings) {
  if (settings.domains.length && domainMatches(hostnameOf(item.url), settings.domains)) {
    return true;
  }
  if (settings.exts.length) {
    const ext = extensionOf(item.suggestedFilename || item.filename, item.url);
    if (ext && settings.exts.indexOf(ext) !== -1) return true;
  }
  return false;
}

async function loadCatchSettings() {
  try {
    const stored = await api.storage.local.get([CATCH_KEY, SKIP_DOMAINS_KEY, SKIP_EXTS_KEY]);
    return {
      enabled: stored[CATCH_KEY] !== false,
      domains: parseList(stored[SKIP_DOMAINS_KEY]),
      exts: parseExts(stored[SKIP_EXTS_KEY])
    };
  } catch (err) {
    return { enabled: false, domains: [], exts: [] };
  }
}

async function catchDownload(item) {
  if (!item || !/^https?:/i.test(item.url || "")) return;
  if (item.byExtensionId === api.runtime.id) return;
  const settings = await loadCatchSettings();
  if (!settings.enabled) return;
  if (isSkipped(item, settings)) return;

  // Hold the browser's copy first so nothing lands on disk while we decide.
  if (item.canPause && item.state === "in_progress") {
    try {
      await api.downloads.pause(item.id);
    } catch (err) {}
  }
  let current = item;
  try {
    const list = await api.downloads.get(item.id);
    if (list && list[0]) current = list[0];
  } catch (err) {
    return;
  }
  if (current.state === "complete") return;

  try {
    await sendToLotus(current.url, filenameFor(current), defaultQuality(current.url));
  } catch (err) {
    flashFail();
    if (current.paused) {
      try {
        await api.downloads.resume(current.id);
      } catch (err2) {}
    }
    return;
  }

  try {
    await api.downloads.cancel(current.id);
  } catch (err) {}
  try {
    await api.downloads.remove(current.id);
  } catch (err) {}
  flashOk();
}

function flashBadge(color, text, delay) {
  api.browserAction.setBadgeBackgroundColor({ color: color });
  api.browserAction.setBadgeText({ text: text });
  setTimeout(() => api.browserAction.setBadgeText({ text: "" }), delay);
}

function flashOk() {
  flashBadge("#3F7F4F", "OK", 3000);
}

function flashFail() {
  flashBadge("#B4472F", "!", 4000);
}

function looksLikeFilename(text) {
  if (!text || text.length > 200) return null;
  return /\.[a-z0-9]{2,5}$/i.test(text.trim()) ? text.trim() : null;
}

async function registerMenus() {
  await api.contextMenus.removeAll();
  api.contextMenus.create({
    id: "lotus-link",
    title: "Download with Lotus DM",
    contexts: ["link", "image", "audio", "video"]
  });
  api.contextMenus.create({
    id: "lotus-page",
    title: "Send this page to Lotus DM",
    contexts: ["page"]
  });
}

api.runtime.onInstalled.addListener(() => {
  registerMenus();
});

api.runtime.onStartup.addListener(() => {
  registerMenus();
});

api.contextMenus.onClicked.addListener(async (info) => {
  const url = info.linkUrl || info.srcUrl || info.pageUrl;
  if (!url || !/^https?:/i.test(url)) return;
  try {
    await sendToLotus(url, looksLikeFilename(info.linkText), defaultQuality(url));
    flashOk();
  } catch (err) {
    flashFail();
  }
});

api.runtime.onMessage.addListener((message, sender, sendResponse) => {
  if (!message || message.type !== "lotus-add") return;
  const quality =
    typeof message.quality === "string" && message.quality.length <= 20
      ? message.quality
      : null;
  sendToLotus(message.url, message.filename, quality)
    .then((port) => sendResponse({ ok: true, port: port }))
    .catch((err) => sendResponse({ ok: false, error: String(err.message || err) }));
  return true;
});

// Auto-catch: hold every browser download, forward it to Lotus, and drop the
// browser's own copy. Non-http(s) schemes and the skip lists stay untouched.
if (api.downloads && api.downloads.onCreated) {
  api.downloads.onCreated.addListener((item) => {
    catchDownload(item).catch(() => {});
  });
}
