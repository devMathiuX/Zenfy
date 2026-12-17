// Sizes, speeds and durations for people, not engineers.

const UNITS = ["B", "KB", "MB", "GB", "TB"];

export function formatBytes(n: number, locale = "en"): string {
  let v = n;
  let i = 0;
  while (v >= 1000 && i < UNITS.length - 1) {
    v /= 1000;
    i++;
  }
  const digits = i === 0 || v >= 100 ? 0 : v >= 10 ? 1 : 2;
  return `${v.toLocaleString(locale, { maximumFractionDigits: digits })} ${UNITS[i]}`;
}

export function formatSpeed(bytesPerSec: number, locale = "en"): string {
  return `${formatBytes(bytesPerSec, locale)}/s`;
}

export function formatDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return "";
  const s = Math.ceil(seconds);
  if (s < 60) return `${s} s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m} min ${s % 60} s`;
  return `${Math.floor(m / 60)} h ${m % 60} min`;
}
