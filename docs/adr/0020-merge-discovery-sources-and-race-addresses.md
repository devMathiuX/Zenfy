# 0020. Merge mDNS and beacon sightings; race a peer's addresses

- **Status:** Accepted
- **Date:** 2026-12-18
- **Deciders:** Claude (the owner asked not to wait on decisions)

## Context

With every device visible (ADR 0018, 0019), the owner reported three things
on real phones and a Windows PC: devices swap places on the nearby screen,
some actions take a long time for no visible reason, and sending a file from
the iPhone always fails (text works).

- The node kept one record per device and replaced it with whatever source
  reported last. mDNS and the beacon report the same device with different
  addresses, so the record flipped between the two lists. Each flip was a
  new `PeerFound`, and the UI moved the device to the end of its list, which
  is a different spot on the circle. When one source lost the device it was
  removed even if the other still saw it, so it disappeared and came back
  in a new spot.
- Sending tried a peer's addresses one by one with a 5 s timeout each. mDNS
  records often carry addresses this device can't reach (link-local IPv6
  without a scope, VPN or second-interface IPv4), and the record could be
  the mDNS one just because it arrived last: each dead address cost 5 s
  before the next was tried.
- The iOS file and photo pickers return `file://` URLs, which the app passed
  on as if they were paths. Listing the file failed, so every file send from
  an iPhone failed before connecting.

## Decision

- The node keeps one sighting per source and shows their merge (`peers.rs`).
  A device is "found" again only when its merged name, type or addresses
  change. Addresses are ordered: the one the last connection used, then the
  beacon's (the address its packets came from), then mDNS's, IPv4 first.
- Losing a device in the beacon removes it: the beacon is answered both ways
  (ADR 0019), and some mDNS stacks keep a stale record for up to an hour.
  Losing it in mDNS removes only that sighting. A renamed device's old mDNS
  record no longer reports the device as lost while its new record exists.
- The node and the UI list devices sorted by ID, so a device keeps its spot
  when it is seen again, renamed, or others come and go.
- `connect_any` starts each address 250 ms after the previous one and takes
  the first that connects (as in "Happy Eyeballs", RFC 8305). A dead address
  costs at most 250 ms instead of 5 s.
- The app turns `file://` URLs into paths before sending.
- Trust stays tied to the device key. The saved name of a trusted device is
  updated when it connects or is seen under a new name, so the trust list
  doesn't look like a different device.

## Consequences

- A device seen only through a stale mDNS record still shows until the record
  expires, as before; the beacon removes it sooner wherever it runs.
- Connecting may open a few QUIC handshakes at once for a peer with many
  addresses; the losers are dropped as soon as one wins.
