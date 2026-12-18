# 0016. Nudge discovered peers so firewalls let them connect first

- **Status:** Accepted
- **Date:** 2026-12-18
- **Deciders:** Claude (the owner asked not to wait on decisions)

## Context

Testing on a real Android phone and a Windows PC, the owner found that a
transfer from the phone to the PC failed with "Can't reach {name}" until the
PC had sent something to the phone first. After that, both directions worked.

Windows Defender Firewall drops unsolicited inbound UDP to an app the user
has not allowed. That happens when the "allow access" prompt was dismissed,
or when Wi-Fi is marked as a Public network and only Private was allowed
(the default choice in the prompt). The firewall is stateful: once Zenfy
sends a datagram from its QUIC socket to `ip:port`, replies from that
`ip:port` are let in for a while (about a minute for UDP). A phone opens its
QUIC connections from the same socket and port that it announces, so a
packet from the PC to that port is enough to let the phone's connection in.

The same failure was reproduced on Linux with a stateful `iptables` rule
(drop new inbound UDP to the receiver's port, accept established): `main`
fails with "Can't reach that device"; with this change the send succeeds.

## Decision

We will send one tiny non-QUIC datagram (one zero byte) from the QUIC socket
to every address of every discovered peer: once when a peer is found or its
addresses change, and every 15 s after that (`Endpoint::nudge`, `nudge_loop`
in `zenfy-core`). Receivers drop it: it is too short to parse as QUIC, and
quinn never answers it.

## Alternatives considered

- **Add a firewall rule in the Windows installer.** Needs admin rights (the
  NSIS installer is per-user), and an explicit block rule, which Windows
  creates when the user dismisses the prompt, wins over an allow rule. Still
  worth doing later for perMachine installs; it doesn't replace this.
- **Reverse connect:** when the phone can't reach the PC, ask it over
  multicast to connect back. Needs a protocol change and multicast inbound,
  which the same firewall may block.
- **Only tell the user.** A hint in the error helps, but most people won't
  find Windows' firewall settings.

## Consequences

- Phone to PC works on first contact as long as the PC sees the phone in its
  Nearby list, even with the firewall blocking Zenfy.
- It doesn't help when the PC can't discover the phone at all (multicast
  blocked too), or across NAT. Manual pairing by QR from the PC side still
  works in that case.
- Cost: one 1-byte datagram per peer address every 15 s. Harmless to older
  Zenfy versions, which drop it the same way.
- Not testable in CI on Windows; covered by a loopback test that nudges are
  ignored, and by the manual `iptables` reproduction above.
