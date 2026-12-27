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
    Batch(Vec<Value>, usize, OwnedSemaphorePermit),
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

/// Only restore checks lost by SDK deserialization. Every valid request is
/// still dispatched through rmcp, including grant checks and negotiation.
fn preflight(frame: &Value, subscriptions: bool) -> Option<Value> {
    let id = frame.get("id")?;
    if frame
        .pointer("/params/_meta/io.modelcontextprotocol~1protocolVersion")?
        .as_str()?
        != "2026-07-28"
    {
        return None;
    }
    match frame.get("method")?.as_str()? {
        "subscriptions/listen" if subscriptions => {
            let tasks = frame.pointer("/params/notifications/taskIds")?;
            if !tasks
                .as_array()
                .is_some_and(|ids| ids.iter().all(Value::is_string))
            {
                return Some(error(
                    id.clone(),
                    -32602,
                    "taskIds must be an array of strings",
                ));
            }
            if frame.pointer("/params/_meta/io.modelcontextprotocol~1clientCapabilities/extensions/io.modelcontextprotocol~1tasks").is_none() {
                let mut response = error(id.clone(), -32021, "missing required client capability");
                response["error"]["data"] = json!({"requiredCapabilities":{"extensions":{"io.modelcontextprotocol/tasks":{}}}});
                return Some(response);
            }
            None
        }
        _ => None,
    }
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
            return Ok(());
        }
        let frame: Value = match serde_json::from_slice(&line) {
            Ok(frame) => frame,
            Err(_) => {
                let _ = output
                    .send(Output::Frame(error(Value::Null, -32700, "parse error")))
                    .await;
                continue;
            }
        };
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
                    .send(Output::Batch(ids, reserved, permit))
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
                        && let Some(response) = preflight(&member, subscriptions)
                    {
                        output
                            .send(Output::Frame(response))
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
            Output::Batch(ids, reserved, permit) => {
                batches.insert(
                    serial,
                    Batch {
                        ids,
                        responses: Vec::new(),
                        size: reserved,
                        _permit: permit,
                    },
                );
                serial = serial.wrapping_add(1);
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
