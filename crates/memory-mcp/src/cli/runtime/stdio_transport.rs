//! Bounded JSON-lines framing around the SDK's ordinary request dispatcher.
//!
//! rmcp's typed codec cannot represent historical JSON-RPC batches and loses
//! malformed known requests and extension fields during deserialization.
use std::collections::HashMap;
use std::io;
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

use rmcp::RoleServer;
use rmcp::service::{RxJsonRpcMessage, TxJsonRpcMessage};
use rmcp::transport::Transport;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};
use tokio::task::JoinHandle;

const MAX_FRAME: usize = 16 * 1024 * 1024;
const MAX_BATCH: usize = 64;
const MAX_BATCH_OUTPUT: usize = 16 * 1024 * 1024;
const MAX_PENDING_BATCHES: usize = 8;
const UNNEGOTIATED: u8 = 0;
const LEGACY_BATCHES: u8 = 1;
const SINGLE_MESSAGES: u8 = 2;

enum Output {
    Frame(Value),
    Batch(Batch),
    Cancel(Value),
}

pub(super) struct StdioTransport {
    input: mpsc::Receiver<RxJsonRpcMessage<RoleServer>>,
    output: mpsc::Sender<Output>,
    reader: JoinHandle<()>,
    writer: Option<JoinHandle<io::Result<()>>>,
}

impl StdioTransport {
    pub(super) fn new(
        input: impl AsyncRead + Unpin + Send + 'static,
        output: impl AsyncWrite + Unpin + Send + 'static,
        subscriptions: bool,
    ) -> Self {
        let (input_tx, input_rx) = mpsc::channel(16);
        let (output_tx, output_rx) = mpsc::channel(16);
        let reader_output = output_tx.clone();
        let protocol = Arc::new(AtomicU8::new(UNNEGOTIATED));
        let writer_protocol = protocol.clone();
        let reader = tokio::spawn(async move {
            let _ = read_frames(input, input_tx, reader_output, subscriptions, protocol).await;
        });
        Self {
            input: input_rx,
            output: output_tx,
            reader,
            writer: Some(tokio::spawn(write_frames(
                output,
                output_rx,
                writer_protocol,
            ))),
        }
    }
}

impl Drop for StdioTransport {
    fn drop(&mut self) {
        self.reader.abort();
        if let Some(writer) = &self.writer {
            writer.abort();
        }
    }
}

impl Transport<RoleServer> for StdioTransport {
    type Error = io::Error;

    fn send(
        &mut self,
        item: TxJsonRpcMessage<RoleServer>,
    ) -> impl Future<Output = io::Result<()>> + Send + 'static {
        let output = self.output.clone();
        async move {
            let frame = serde_json::to_value(item)?;
            output
                .send(Output::Frame(frame))
                .await
                .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "stdio writer closed"))
        }
    }

    async fn receive(&mut self) -> Option<RxJsonRpcMessage<RoleServer>> {
        self.input.recv().await
    }

    async fn close(&mut self) -> io::Result<()> {
        self.reader.abort();
        let (replacement, _) = mpsc::channel(1);
        let previous = std::mem::replace(&mut self.output, replacement);
        drop(previous);
        if let Some(mut writer) = self.writer.take() {
            match tokio::time::timeout(std::time::Duration::from_millis(500), &mut writer).await {
                Ok(result) => result.map_err(io::Error::other)?,
                Err(_) => {
                    writer.abort();
                    Ok(())
                }
            }
        } else {
            Ok(())
        }
    }
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc":"2.0", "id":id, "error":{"code":code,"message":message}})
}

fn oversized_response(id: Value) -> Value {
    error(id, -32603, "batch member response too large")
}

fn canonical_id(id: Value) -> Value {
    serde_json::from_value::<rmcp::model::RequestId>(id.clone())
        .ok()
        .and_then(|id| serde_json::to_value(id).ok())
        .unwrap_or(id)
}

async fn read_frames(
    input: impl AsyncRead + Unpin,
    incoming: mpsc::Sender<RxJsonRpcMessage<RoleServer>>,
    output: mpsc::Sender<Output>,
    subscriptions: bool,
    protocol: Arc<AtomicU8>,
) -> io::Result<()> {
    let mut input = BufReader::new(input);
    let slots = std::sync::Arc::new(Semaphore::new(MAX_PENDING_BATCHES));
    loop {
        let mut line = Vec::new();
        let size = (&mut input)
            .take((MAX_FRAME + 1) as u64)
            .read_until(b'\n', &mut line)
            .await?;
        if size == 0 {
            return Ok(());
        }
        if size > MAX_FRAME {
            let _ = output
                .send(Output::Frame(error(
                    Value::Null,
                    -32600,
                    "stdio frame too large",
                )))
                .await;
            if !line.ends_with(b"\n") {
                loop {
                    let chunk = input.fill_buf().await?;
                    if chunk.is_empty() {
                        return Ok(());
                    }
                    let newline = chunk.iter().position(|byte| *byte == b'\n');
                    let consumed = newline.map_or(chunk.len(), |position| position + 1);
                    input.consume(consumed);
                    if newline.is_some() {
                        break;
                    }
                }
            }
            continue;
        }
        let mut frame: Value = match serde_json::from_slice(&line) {
            Ok(frame) => frame,
            Err(_) => {
                let _ = output
                    .send(Output::Frame(error(Value::Null, -32700, "parse error")))
                    .await;
                continue;
            }
        };
        if let Some(members) = frame.as_array_mut() {
            for member in members {
                if let Some(id) = member.get_mut("id") {
                    *id = canonical_id(id.take());
                }
            }
        } else if let Some(id) = frame.get_mut("id") {
            *id = canonical_id(id.take());
        }
        let members = if let Value::Array(members) = frame {
            let initial_legacy_batch = protocol.load(Ordering::Acquire) == UNNEGOTIATED
                && members
                    .iter()
                    .find(|member| member.get("id").is_some())
                    .is_some_and(|request| {
                        request.get("method").and_then(Value::as_str) == Some("initialize")
                            && request
                                .pointer("/params/protocolVersion")
                                .and_then(Value::as_str)
                                == Some("2025-03-26")
                    });
            if (protocol.load(Ordering::Acquire) != LEGACY_BATCHES && !initial_legacy_batch)
                || members.is_empty()
                || members.len() > MAX_BATCH
            {
                let _ = output
                    .send(Output::Frame(error(
                        Value::Null,
                        -32600,
                        "invalid JSON-RPC batch",
                    )))
                    .await;
                continue;
            }
            let Ok(permit) = slots.clone().try_acquire_owned() else {
                output
                    .send(Output::Frame(error(
                        Value::Null,
                        -32600,
                        "too many pending JSON-RPC batches",
                    )))
                    .await
                    .map_err(io::Error::other)?;
                continue;
            };
            let ids: Vec<_> = members
                .iter()
                .filter_map(|member| {
                    if member.get("method").is_some() {
                        member.get("id").cloned()
                    } else if member.get("result").is_some() || member.get("error").is_some() {
                        None
                    } else {
                        Some(member.get("id").cloned().unwrap_or(Value::Null))
                    }
                })
                .collect();
            if !ids.is_empty() {
                let reserved = ids.iter().try_fold(2 + ids.len(), |size, id| {
                    serde_json::to_vec(&oversized_response(id.clone()))
                        .map(|bytes| size + bytes.len())
                })?;
                if reserved > MAX_BATCH_OUTPUT {
                    output
                        .send(Output::Frame(error(
                            Value::Null,
                            -32600,
                            "JSON-RPC batch response identifiers too large",
                        )))
                        .await
                        .map_err(io::Error::other)?;
                    continue;
                }
                output
                    .send(Output::Batch(Batch {
                        ids,
                        responses: Vec::new(),
                        size: reserved,
                        initialize: members
                            .iter()
                            .find(|member| {
                                member.get("method").and_then(Value::as_str) == Some("initialize")
                            })
                            .and_then(|member| member.get("id").cloned()),
                        _permit: permit,
                    }))
                    .await
                    .map_err(io::Error::other)?;
            }
            members
        } else {
            vec![frame]
        };
        for member in members {
            match serde_json::from_value(member.clone()) {
                Ok(message) => {
                    if matches!(&message, rmcp::model::JsonRpcMessage::Request(request)
                        if matches!(&request.request, rmcp::model::ClientRequest::SubscriptionsListenRequest(_)))
                        && subscriptions
                        && let Some(error) = crate::mcp::method::task_subscription_error(&member)
                    {
                        output
                            .send(Output::Frame(
                                json!({"jsonrpc":"2.0","id":member["id"],"error":error}),
                            ))
                            .await
                            .map_err(io::Error::other)?;
                        continue;
                    }
                    if member.get("id").is_some()
                        && member
                            .pointer("/params/_meta/io.modelcontextprotocol~1protocolVersion")
                            .and_then(Value::as_str)
                            == Some("2026-07-28")
                        && member
                            .pointer("/params/_meta/io.modelcontextprotocol~1clientCapabilities")
                            .is_some_and(Value::is_object)
                    {
                        let _ = protocol.compare_exchange(
                            UNNEGOTIATED,
                            SINGLE_MESSAGES,
                            Ordering::AcqRel,
                            Ordering::Acquire,
                        );
                    }
                    if let rmcp::model::JsonRpcMessage::Notification(notification) = &message
                        && let rmcp::model::ClientNotification::CancelledNotification(cancel) =
                            &notification.notification
                        && let Some(id) = &cancel.params.request_id
                    {
                        output
                            .send(Output::Cancel(serde_json::to_value(id)?))
                            .await
                            .map_err(io::Error::other)?;
                    }
                    incoming.send(message).await.map_err(io::Error::other)?;
                }
                Err(_) if member.get("id").is_some() || member.get("method").is_none() => {
                    output
                        .send(Output::Frame(error(
                            member.get("id").cloned().unwrap_or(Value::Null),
                            -32600,
                            "invalid request",
                        )))
                        .await
                        .map_err(io::Error::other)?;
                }
                Err(_) => {} // A malformed notification never receives a response.
            }
        }
    }
}

struct Batch {
    ids: Vec<Value>,
    responses: Vec<Value>,
    size: usize,
    initialize: Option<Value>,
    _permit: OwnedSemaphorePermit,
}

async fn write_frames(
    mut output: impl AsyncWrite + Unpin,
    mut frames: mpsc::Receiver<Output>,
    protocol: Arc<AtomicU8>,
) -> io::Result<()> {
    let mut batches: HashMap<u64, Batch> = HashMap::new();
    let mut serial = 0u64;
    while let Some(frame) = frames.recv().await {
        let frame = match frame {
            Output::Batch(batch) => {
                batches.insert(serial, batch);
                serial = serial.wrapping_add(1);
                continue;
            }
            Output::Cancel(id) => {
                let batch_id = batches.iter().find_map(|(key, batch)| {
                    (batch.initialize.as_ref() != Some(&id) && batch.ids.contains(&id))
                        .then_some(*key)
                });
                let Some(key) = batch_id else { continue };
                let Some(batch) = batches.get_mut(&key) else {
                    continue;
                };
                batch.ids.retain(|pending| pending != &id);
                if !batch.ids.is_empty() {
                    continue;
                }
                let Some(batch) = batches.remove(&key) else {
                    continue;
                };
                if batch.responses.is_empty() {
                    continue;
                }
                let mut bytes = serde_json::to_vec(&batch.responses)?;
                bytes.push(b'\n');
                output.write_all(&bytes).await?;
                output.flush().await?;
                continue;
            }
            Output::Frame(frame) => frame,
        };
        if let Some(version) = frame
            .pointer("/result/protocolVersion")
            .and_then(Value::as_str)
        {
            protocol.store(
                if version == "2025-03-26" {
                    LEGACY_BATCHES
                } else {
                    SINGLE_MESSAGES
                },
                Ordering::Release,
            );
        }
        let batch_id = if frame.get("result").is_some() || frame.get("error").is_some() {
            frame.get("id").and_then(|id| {
                batches
                    .iter()
                    .find_map(|(key, batch)| batch.ids.contains(id).then_some(*key))
            })
        } else {
            None
        };
        let frame = if let Some(key) = batch_id {
            let Some(batch) = batches.get_mut(&key) else {
                continue;
            };
            if let Some(position) = batch.ids.iter().position(|id| frame.get("id") == Some(id)) {
                batch.ids.swap_remove(position);
            }
            let size = serde_json::to_vec(&frame)?.len();
            let fallback = oversized_response(frame["id"].clone());
            let reserved = serde_json::to_vec(&fallback)?.len();
            let frame = if size > MAX_BATCH_OUTPUT - batch.size + reserved {
                fallback
            } else {
                frame
            };
            batch.size = batch.size - reserved + serde_json::to_vec(&frame)?.len();
            batch.responses.push(frame);
            if !batch.ids.is_empty() {
                continue;
            }
            let Some(batch) = batches.remove(&key) else {
                continue;
            };
            Value::Array(batch.responses)
        } else {
            frame
        };
        let mut bytes = serde_json::to_vec(&frame)?;
        bytes.push(b'\n');
        output.write_all(&bytes).await?;
        output.flush().await?;
    }
    output.shutdown().await
}

#[cfg(test)]
mod integration_tests {
    use super::StdioTransport;
    use rmcp::RoleServer;
    use rmcp::service::{RxJsonRpcMessage, TxJsonRpcMessage};
    use rmcp::transport::Transport;
    use serde_json::{Value, json};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};

    struct Session {
        transport: StdioTransport,
        input: DuplexStream,
        output: BufReader<DuplexStream>,
    }

    impl Session {
        async fn initialized() -> Self {
            let (input, server_input) = tokio::io::duplex(8192);
            let (server_output, output) = tokio::io::duplex(8192);
            let mut session = Self {
                transport: StdioTransport::new(server_input, server_output, false),
                input,
                output: BufReader::new(output),
            };
            session.write(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
                "protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"test","version":"1"}
            }})).await;
            session.receive().await;
            session.reply(json!({"jsonrpc":"2.0","id":1,"result":{
                "protocolVersion":"2025-03-26","capabilities":{},"serverInfo":{"name":"test","version":"1"}
            }})).await;
            session.read().await;
            session
        }

        async fn write(&mut self, frame: Value) {
            let mut bytes = serde_json::to_vec(&frame).expect("serialize frame");
            bytes.push(b'\n');
            self.input.write_all(&bytes).await.expect("write frame");
        }

        async fn receive(&mut self) -> RxJsonRpcMessage<RoleServer> {
            tokio::time::timeout(std::time::Duration::from_secs(3), self.transport.receive())
                .await
                .expect("bounded incoming message")
                .expect("incoming message")
        }

        async fn reply(&mut self, frame: Value) {
            let message: TxJsonRpcMessage<RoleServer> =
                serde_json::from_value(frame).expect("typed reply");
            self.transport.send(message).await.expect("send reply");
        }

        async fn read(&mut self) -> Value {
            let mut line = String::new();
            tokio::time::timeout(
                std::time::Duration::from_secs(3),
                self.output.read_line(&mut line),
            )
            .await
            .expect("bounded output frame")
            .expect("read output frame");
            serde_json::from_str(&line).expect("JSON-RPC output")
        }
    }

    #[tokio::test]
    async fn cancellation_releases_batch_siblings_and_pending_slots() {
        let mut session = Session::initialized().await;
        // Exceed the pending-batch cap while each canceled request deliberately
        // receives no SDK reply. Each completed sibling must remain observable.
        for id in 2..12 {
            session
                .write(json!([
                    {"jsonrpc":"2.0","id":id,"method":"ping"},
                    {"jsonrpc":"2.0","id":id + 100,"method":"ping"}
                ]))
                .await;
            session.receive().await;
            session.receive().await;
            session
                .reply(json!({"jsonrpc":"2.0","id":id + 100,"result":{}}))
                .await;
            session.write(json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":id}})).await;
            session.receive().await;
            assert_eq!(
                session.read().await,
                json!([{"jsonrpc":"2.0","id":id + 100,"result":{}}])
            );
        }
        session.transport.close().await.expect("close transport");
    }

    #[tokio::test]
    async fn integral_numeric_batch_ids_match_sdk_normalized_replies() {
        let mut session = Session::initialized().await;
        session
            .write(json!([
                {"jsonrpc":"2.0","id":2.0,"method":"ping"},
                {"jsonrpc":"2.0","id":3,"method":"ping"}
            ]))
            .await;
        session.receive().await;
        session.receive().await;
        session
            .reply(json!({"jsonrpc":"2.0","id":2,"result":{}}))
            .await;
        session
            .reply(json!({"jsonrpc":"2.0","id":3,"result":{}}))
            .await;
        assert_eq!(
            session.read().await,
            json!([
                {"jsonrpc":"2.0","id":2,"result":{}},
                {"jsonrpc":"2.0","id":3,"result":{}}
            ])
        );
        session.transport.close().await.expect("close transport");
    }

    #[tokio::test]
    async fn oversized_line_is_drained_before_the_next_request() {
        let mut session = Session::initialized().await;
        let chunk = [b'x'; 8192];
        for _ in 0..2049 {
            session
                .input
                .write_all(&chunk)
                .await
                .expect("write oversized line chunk");
        }
        session
            .input
            .write_all(b"\n")
            .await
            .expect("finish oversized line");
        let rejected = session.read().await;
        assert_eq!(rejected["error"]["code"], -32600);
        session
            .write(json!({"jsonrpc":"2.0","id":2,"method":"ping"}))
            .await;
        session.receive().await;
        session
            .reply(json!({"jsonrpc":"2.0","id":2,"result":{}}))
            .await;
        assert_eq!(session.read().await["id"], 2);
        session.transport.close().await.expect("close transport");
    }
}
