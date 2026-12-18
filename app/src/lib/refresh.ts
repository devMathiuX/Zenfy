/** Fast searches right after Zenfy comes to the front, when the user is
 * waiting to see a device, then a slow background pace. */
export const FAST_MS = 2_000;
export const FAST_FOR_MS = 20_000;
export const SLOW_MS = 10_000;

/** Delay before the next device search, given the time since Zenfy was
 * opened or last came back to the front. */
export function nextRefreshDelay(sinceWakeMs: number): number {
  return sinceWakeMs < FAST_FOR_MS ? FAST_MS : SLOW_MS;
}
