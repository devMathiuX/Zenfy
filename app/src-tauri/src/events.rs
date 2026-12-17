//! Core events turned into plain JSON for the UI.
//!
//! The UI never sees core types directly. Progress is coalesced here so a
//! transfer of 10,000 files doesn't flood the webview with 10,000 messages.

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use zenfy_core::{
    DeviceType, DiscoveredPeer, Event, FailureKind, IncomingItem, ItemKind, PeerInfo, Role,
    SessionId,
};

/// A device as the UI shows it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UiPeer {
    pub id: String,
    pub name: String,
    pub device_type: &'static str,
}

impl From<&DiscoveredPeer> for UiPeer {
    fn from(p: &DiscoveredPeer) -> Self {
        Self {
            id: p.id.to_string(),
            name: p.name.clone(),
            device_type: device_type(p.dtype),
        }
    }
}

impl From<&PeerInfo> for UiPeer {
    fn from(p: &PeerInfo) -> Self {
        Self {
            id: p.id.to_string(),
            name: p.name.clone(),
            device_type: device_type(p.dtype),
        }
    }
}

/// Stable string for a device type, used for glyphs.
#[must_use]
pub fn device_type(t: DeviceType) -> &'static str {
    match t {
        DeviceType::Phone => "phone",
        DeviceType::Tablet => "tablet",
        DeviceType::Desktop => "desktop",
        DeviceType::Laptop => "laptop",
        DeviceType::Unknown => "unknown",
    }
}

/// One offered item.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UiItem {
    pub id: u32,
    pub path: String,
    pub kind: &'static str,
    pub size: u64,
    pub text: Option<String>,
    pub ok: bool,
}

impl From<&IncomingItem> for UiItem {
    fn from(i: &IncomingItem) -> Self {
        Self {
            id: i.id,
            path: i.rel_path.clone(),
            kind: match i.kind {
                ItemKind::File => "file",
                ItemKind::Dir => "dir",
                ItemKind::Text => "text",
            },
            size: i.size,
            text: i.text.clone(),
            ok: i.path_ok,
        }
    }
}

/// Bytes done for one item.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ItemProgress {
    pub item_id: u32,
    pub done: u64,
    pub total: u64,
}

/// Everything the UI listens to, on the `zenfy://event` channel.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "camelCase")]
#[serde(rename_all_fields = "camelCase")]
pub enum UiEvent {
    PeerFound {
        peer: UiPeer,
    },
    PeerLost {
        id: String,
    },
    PairingCode {
        session: SessionId,
        peer: UiPeer,
        digits: String,
        emoji: Vec<&'static str>,
        changed: bool,
    },
    Paired {
        peer: UiPeer,
    },
    IncomingOffer {
        session: SessionId,
        peer: UiPeer,
        items: Vec<UiItem>,
        verified: bool,
        total: u64,
    },
    Progress {
        session: SessionId,
        items: Vec<ItemProgress>,
    },
    ItemCompleted {
        session: SessionId,
        item_id: u32,
        path: Option<String>,
    },
    ItemFailed {
        session: SessionId,
        item_id: u32,
        reason: u16,
    },
    TextReceived {
        session: SessionId,
        text: String,
    },
    SessionStarted {
        session: SessionId,
        role: &'static str,
    },
    SessionDone {
        session: SessionId,
        role: &'static str,
        peer: UiPeer,
        completed: usize,
        failed: usize,
        bytes: u64,
    },
    SessionFailed {
        session: SessionId,
        role: &'static str,
        kind: &'static str,
    },
}

fn role(r: Role) -> &'static str {
    match r {
        Role::Sender => "sender",
        Role::Receiver => "receiver",
    }
}

fn failure(k: FailureKind) -> &'static str {
    match k {
        FailureKind::Declined => "declined",
        FailureKind::Cancelled => "cancelled",
        FailureKind::PairingFailed => "pairingFailed",
        FailureKind::Unreachable => "unreachable",
        FailureKind::IdentityMismatch => "identityMismatch",
        FailureKind::Incompatible => "incompatible",
        FailureKind::Other => "other",
    }
}

/// Collects progress between flushes; everything else passes straight through.
#[derive(Default)]
pub struct Coalescer {
    pending: HashMap<SessionId, HashMap<u32, ItemProgress>>,
    /// Sessions where a known device showed a new key.
    changed: HashSet<SessionId>,
}

impl Coalescer {
    /// Whether there is progress waiting for [`Coalescer::flush`].
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Maps one core event. Returns events to emit now (progress is held).
    #[allow(
        clippy::too_many_lines,
        reason = "one arm per event; splitting hides the mapping"
    )]
    pub fn push(&mut self, event: Event) -> Vec<UiEvent> {
        let ui = match event {
            Event::Progress {
                session,
                item_id,
                done,
                total,
            } => {
                self.pending.entry(session).or_default().insert(
                    item_id,
                    ItemProgress {
                        item_id,
                        done,
                        total,
                    },
                );
                return Vec::new();
            }
            Event::PeerFound(p) => UiEvent::PeerFound { peer: (&p).into() },
            Event::PeerLost(id) => UiEvent::PeerLost { id: id.to_string() },
            Event::PairingCode {
                session,
                peer,
                code,
            } => UiEvent::PairingCode {
                session,
                peer: (&peer).into(),
                digits: code.digits,
                emoji: code.emoji.to_vec(),
                changed: self.changed.remove(&session),
            },
            Event::FingerprintChanged { session, .. } => {
                // The code follows as a PairingCode event, shown as a warning.
                self.changed.insert(session);
                return Vec::new();
            }
            Event::Paired { peer } => UiEvent::Paired {
                peer: (&peer).into(),
            },
            Event::IncomingOffer {
                session,
                peer,
                items,
                verified,
            } => UiEvent::IncomingOffer {
                session,
                peer: (&peer).into(),
                total: items.iter().map(|i| i.size).sum(),
                items: items.iter().map(UiItem::from).collect(),
                verified,
            },
            Event::ItemCompleted {
                session,
                item_id,
                path,
            } => {
                // Send the final progress first so bars reach 100 %.
                let mut out = self.flush_session(session);
                out.push(UiEvent::ItemCompleted {
                    session,
                    item_id,
                    path: path.map(|p| p.to_string_lossy().into_owned()),
                });
                return out;
            }
            Event::ItemFailed {
                session,
                item_id,
                reason,
            } => UiEvent::ItemFailed {
                session,
                item_id,
                reason,
            },
            Event::TextReceived { session, text } => UiEvent::TextReceived { session, text },
            Event::SessionStarted { session, role: r } => UiEvent::SessionStarted {
                session,
                role: role(r),
            },
            Event::SessionDone {
                session,
                role: r,
                outcome,
            } => {
                let mut out = self.flush_session(session);
                out.push(UiEvent::SessionDone {
                    session,
                    role: role(r),
                    peer: (&outcome.peer).into(),
                    completed: outcome.completed.len(),
                    failed: outcome.failed.len(),
                    bytes: outcome.bytes,
                });
                return out;
            }
            Event::SessionFailed {
                session,
                role: r,
                kind,
                ..
            } => {
                self.pending.remove(&session);
                UiEvent::SessionFailed {
                    session,
                    role: role(r),
                    kind: failure(kind),
                }
            }
        };
        vec![ui]
    }

    fn flush_session(&mut self, session: SessionId) -> Vec<UiEvent> {
        self.pending
            .remove(&session)
            .map(|items| UiEvent::Progress {
                session,
                items: sorted(items),
            })
            .into_iter()
            .collect()
    }

    /// Emits all held progress, one event per session.
    pub fn flush(&mut self) -> Vec<UiEvent> {
        let mut out: Vec<UiEvent> = self
            .pending
            .drain()
            .map(|(session, items)| UiEvent::Progress {
                session,
                items: sorted(items),
            })
            .collect();
        out.sort_by_key(|e| match e {
            UiEvent::Progress { session, .. } => *session,
            _ => 0,
        });
        out
    }
}

fn sorted(items: HashMap<u32, ItemProgress>) -> Vec<ItemProgress> {
    let mut v: Vec<_> = items.into_values().collect();
    v.sort_by_key(|p| p.item_id);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn progress(session: SessionId, item_id: u32, done: u64) -> Event {
        Event::Progress {
            session,
            item_id,
            done,
            total: 100,
        }
    }

    #[test]
    fn progress_is_coalesced_per_item() {
        let mut c = Coalescer::default();
        for done in [10, 20, 30] {
            assert_eq!(c.push(progress(1, 0, done)), vec![]);
        }
        assert_eq!(c.push(progress(1, 1, 5)), vec![]);
        assert_eq!(c.push(progress(2, 0, 50)), vec![]);
        assert!(c.is_dirty());
        let out = c.flush();
        assert_eq!(
            out,
            vec![
                UiEvent::Progress {
                    session: 1,
                    items: vec![
                        ItemProgress {
                            item_id: 0,
                            done: 30,
                            total: 100
                        },
                        ItemProgress {
                            item_id: 1,
                            done: 5,
                            total: 100
                        },
                    ],
                },
                UiEvent::Progress {
                    session: 2,
                    items: vec![ItemProgress {
                        item_id: 0,
                        done: 50,
                        total: 100
                    }],
                },
            ]
        );
        assert!(!c.is_dirty());
    }

    #[test]
    fn completion_flushes_its_session_first() {
        let mut c = Coalescer::default();
        c.push(progress(1, 0, 100));
        c.push(progress(2, 0, 1));
        let out = c.push(Event::ItemCompleted {
            session: 1,
            item_id: 0,
            path: None,
        });
        assert_eq!(out.len(), 2);
        assert!(matches!(out[0], UiEvent::Progress { session: 1, .. }));
        assert!(matches!(out[1], UiEvent::ItemCompleted { session: 1, .. }));
        assert!(c.is_dirty(), "session 2 still pending");
    }

    #[test]
    fn json_shape_is_camel_case_and_tagged() {
        let e = UiEvent::ItemCompleted {
            session: 3,
            item_id: 7,
            path: Some("/tmp/a".into()),
        };
        let json = serde_json::to_string(&e).unwrap_or_default();
        assert_eq!(
            json,
            r#"{"type":"itemCompleted","session":3,"itemId":7,"path":"/tmp/a"}"#
        );
    }
}
