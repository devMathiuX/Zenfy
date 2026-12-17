//! Framed reads and writes on the control stream.

use quinn::{RecvStream, SendStream};
use tokio::sync::mpsc;
use zenfy_proto::{Message, decode_body, encode, frame_len};

use crate::session::SessionError;

/// Reads the next known message, skipping unknown optional ones.
pub(crate) async fn read_msg(recv: &mut RecvStream) -> Result<Message, SessionError> {
    loop {
        let mut prefix = [0u8; 4];
        recv.read_exact(&mut prefix)
            .await
            .map_err(SessionError::from_read_exact)?;
        let len = frame_len(prefix).map_err(|e| SessionError::Protocol(e.to_string()))?;
        let mut body = vec![0u8; len];
        recv.read_exact(&mut body)
            .await
            .map_err(SessionError::from_read_exact)?;
        if let Some(msg) = decode_body(&body).map_err(|e| SessionError::Protocol(e.to_string()))? {
            return Ok(msg);
        }
    }
}

/// Writes one message.
pub(crate) async fn write_msg(send: &mut SendStream, msg: &Message) -> Result<(), SessionError> {
    let bytes = encode(msg).map_err(|e| SessionError::Protocol(e.to_string()))?;
    send.write_all(&bytes)
        .await
        .map_err(|e| SessionError::Stream(e.to_string()))
}

/// Spawns a task that owns the send half and writes queued messages in order.
///
/// The stream is finished when every sender handle is dropped.
pub(crate) fn spawn_writer(
    mut send: SendStream,
) -> (
    mpsc::Sender<Message>,
    tokio::task::JoinHandle<Result<(), SessionError>>,
) {
    let (tx, mut rx) = mpsc::channel::<Message>(256);
    let handle = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            write_msg(&mut send, &msg).await?;
        }
        let _ = send.finish();
        Ok(())
    });
    (tx, handle)
}

/// Spawns a task that owns the receive half and forwards messages in order.
///
/// `read_msg` is not cancel-safe (a partially read frame would be lost), so
/// code that waits on the control stream inside `select!` must use this
/// channel instead. The channel ends after the first error.
pub(crate) fn spawn_reader(
    mut recv: RecvStream,
) -> (
    mpsc::Receiver<Result<Message, SessionError>>,
    tokio::task::JoinHandle<()>,
) {
    let (tx, rx) = mpsc::channel(256);
    let handle = tokio::spawn(async move {
        loop {
            let msg = read_msg(&mut recv).await;
            let failed = msg.is_err();
            if tx.send(msg).await.is_err() || failed {
                break;
            }
        }
    });
    (rx, handle)
}
