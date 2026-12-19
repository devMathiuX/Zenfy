# 0021. Announce the beacon every 10 seconds

- **Status:** Accepted
- **Date:** 2026-12-19
- **Deciders:** Claude (the owner asked not to wait on decisions)

## Context

With 0.1.2 the owner saw the reverse of the problem ADR 0019 fixed: Android
and Windows list the iPhone, but the iPhone lists nobody.

A sideloaded iPhone can receive multicast but can't send it (ADR 0018). It
can't send an mDNS query or a beacon, so it can't ask who is there. It only
learns about others from what they send on their own. Until now the beacon
announced at 0, 1, 3, 7, 15 and 31 s after start and then went quiet,
counting on newcomers to announce themselves and get a reply. mDNS
announces once at registration. So once a PC or Android phone had been
running for half a minute, it only spoke up again when its own app was on
screen and refreshing. The owner holds the iPhone while the other devices'
windows are hidden or their screens are off, so the iPhone heard nothing.

Reproduced with two network namespaces: a CLI receiver running for 40 s,
then an iPhone-like node (outgoing multicast dropped) watching for 90 s saw
nothing. With the change below it found the receiver after 4 s and kept it.

## Decision

- After the start-up burst (0, 1, 3, 7 s), every device announces its beacon
  every 10 s, whether or not its app is on screen.
- A device whose beacon hasn't been heard for 35 s (three announcements) is
  dropped. The check now runs on every announcement, not only while the UI
  refreshes.
- Replies to an announcement (multicast and unicast to the sender, ADR 0019)
  stay, with their 5 s cooldown, so a newcomer is still seen at once and an
  iPhone keeps answering the PC, which keeps it listed there.

## Consequences

- One signed beacon (under 200 bytes) per device every 10 s on the LAN,
  plus the replies. Negligible on Wi-Fi.
- An Android phone in Doze may announce late; it is dropped from the list
  after 35 s and comes back on its next announcement.
