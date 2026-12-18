# 0019. Answer beacons by unicast, so an iPhone is seen without mDNS

- **Status:** Accepted
- **Date:** 2026-12-18
- **Deciders:** Claude (the owner asked not to wait on decisions)

## Context

ADR 0018 made the iPhone announce itself through Bonjour. In the iOS
simulator that works end to end: a long-running `mdns-sd` peer on the Mac
finds the app, loses it when it goes to the background, and finds it again
when it comes back (CI smoke test). On the owner's network it doesn't: with
0.1.1 on every device, the iPhone lists the Android phone and the Windows PC,
but neither lists the iPhone, and sending from the iPhone to the PC hangs at
"waiting to accept" (the PC only opens its firewall to peers it has found,
ADR 0016).

The iPhone hears the others, so multicast reaches it. What it can't do is
send multicast. Reproduced here with two network namespaces, dropping
outgoing multicast in one: that node lists the other, and the other never
lists it. This is the owner's symptom without any Apple code involved. On
the owner's network the other devices also don't pick up the Bonjour record,
for reasons we can't observe from here (Windows firewall rules for
port 5353, or the Android build's mDNS reception), so beacons are what they
actually see each other with.

## Decision

- A beacon reply goes to the multicast group as before **and** by unicast to
  the sender's address and port. An iPhone that hears a PC's beacon answers
  it directly; the PC lists the iPhone and nudges it (ADR 0016), and the
  iPhone can then send to it. A stateful firewall admits the unicast reply
  as an answer to the PC's own multicast.
- Devices keep asking while their list is on screen (refresh, every 2 s for
  20 s after coming to the front, then every 10 s), so a phone that opens
  Zenfy after the PC is listed within one refresh.
- A device found by beacon that hasn't answered for 30 s while we keep
  refreshing is dropped. An iPhone can't send a goodbye, and in the
  background it stops answering.
- Bonjour advertising (ADR 0018) stays: it helps wherever mDNS reception
  works, and costs nothing.

## Alternatives considered

- **iPhone sends unsolicited unicast beacons to the peers it found.** Windows
  drops unsolicited inbound UDP to an app the user hasn't allowed; a reply
  to the PC's own multicast is admitted.
- **Native mDNS on Windows (`DnsServiceRegister`/`DnsServiceBrowse`).** More
  platform code and an unsafe FFI exception, for a problem the beacon already
  covers.

## Consequences

- One extra unicast packet per beacon reply.
- A device that answers neither beacons nor mDNS refreshes drops off a
  refreshing peer's list after 30 s, then comes back on the next mDNS answer.
- Peers learn about an iPhone only from their own beacons, so a PC that has
  been hidden in the tray lists a newly opened iPhone once its window is
  shown again.
