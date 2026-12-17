// Deterministic device avatars (master spec §8.7): the same device ID gives
// the same soft gradient on every peer.

function hash(s: string): number {
  // FNV-1a, 32-bit.
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h;
}

export interface Avatar {
  from: string;
  to: string;
  angle: number;
  /** border-radius for the blob shape */
  shape: string;
}

export function avatarFor(id: string): Avatar {
  const h = hash(id);
  // Hues stay in the calm jade/teal/blue range, with an occasional warm accent.
  const hue1 = 140 + (h % 90);
  const hue2 = (hue1 + 30 + ((h >>> 8) % 60)) % 360;
  const r = (k: number) => 40 + ((h >>> k) % 25);
  return {
    from: `hsl(${hue1} 55% 58%)`,
    to: `hsl(${hue2} 60% 46%)`,
    angle: (h >>> 16) % 360,
    shape: `${r(3)}% ${100 - r(5)}% ${r(7)}% ${100 - r(9)}% / ${r(11)}% ${r(13)}% ${100 - r(15)}% ${100 - r(17)}%`,
  };
}
