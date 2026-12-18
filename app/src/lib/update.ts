// In-app updates (ADR 0016).
//
// Desktop: the Tauri updater plugin reads latest.json from the newest GitHub
// release, checks its signature, installs it and the app restarts.
// Android: no updater plugin exists, so the app asks the GitHub API for the
// newest release and sends the user to the download page for the new APK.

/** The download page (GitHub Pages, built from site/). */
export const DOWNLOAD_PAGE = "https://devmathiux.github.io/Zenfy/";
const LATEST_RELEASE = "https://api.github.com/repos/devMathiuX/Zenfy/releases/latest";

export type UpdateInfo = {
  version: string;
  notes: string;
  /** Desktop: downloads and installs; reports progress from 0 to 1 (or null if unknown). */
  install?: (onProgress: (fraction: number | null) => void) => Promise<void>;
  /** Android: page to open to get the new APK. */
  url?: string;
};

/** Parses "v1.2.3" or "1.2.3-beta.1" into [1, 2, 3]. Pre-release tags are ignored. */
function parts(v: string): number[] {
  return v
    .trim()
    .replace(/^v/i, "")
    .split(/[-+]/)[0]!
    .split(".")
    .map((n) => Number.parseInt(n, 10) || 0);
}

/** True when `latest` is a higher version than `current`. */
export function isNewer(latest: string, current: string): boolean {
  const a = parts(latest);
  const b = parts(current);
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    const d = (a[i] ?? 0) - (b[i] ?? 0);
    if (d !== 0) return d > 0;
  }
  return false;
}

async function desktopUpdate(): Promise<UpdateInfo | null> {
  const { check } = await import("@tauri-apps/plugin-updater");
  const update = await check();
  if (!update) return null;
  return {
    version: update.version,
    notes: update.body ?? "",
    install: async (onProgress) => {
      let total = 0;
      let done = 0;
      await update.downloadAndInstall((e) => {
        if (e.event === "Started") {
          total = e.data.contentLength ?? 0;
          onProgress(total > 0 ? 0 : null);
        } else if (e.event === "Progress") {
          done += e.data.chunkLength;
          onProgress(total > 0 ? Math.min(done / total, 1) : null);
        } else {
          onProgress(1);
        }
      });
      // Windows exits during install; elsewhere restart into the new version.
      const { relaunch } = await import("@tauri-apps/plugin-process");
      await relaunch();
    },
  };
}

async function androidUpdate(current: string): Promise<UpdateInfo | null> {
  const res = await fetch(LATEST_RELEASE, { headers: { Accept: "application/vnd.github+json" } });
  // 404: no release published yet.
  if (res.status === 404) return null;
  if (!res.ok) throw new Error(`GitHub API ${res.status}`);
  const release = (await res.json()) as { tag_name: string; body?: string | null };
  if (!isNewer(release.tag_name, current)) return null;
  return { version: release.tag_name.replace(/^v/i, ""), notes: release.body ?? "", url: DOWNLOAD_PAGE };
}

/**
 * Looks for a newer Zenfy. Returns null when up to date or on a platform
 * without updates (iOS). Throws when the check itself fails.
 */
export async function findUpdate(current: string, mobile: boolean): Promise<UpdateInfo | null> {
  if (!mobile) return desktopUpdate();
  if (/android/i.test(navigator.userAgent)) return androidUpdate(current);
  return null;
}
