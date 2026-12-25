use crate::models::PortableCookie;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use tokio::sync::{Mutex, mpsc, oneshot};
use tokio_tungstenite::{connect_async, tungstenite::Message};

#[derive(Debug, Error)]
pub enum BiDiError {
    #[error("websocket error: {0}")]
    Ws(String),
    #[error("protocol error: {0}")]
    Protocol(String),
    #[error("timeout waiting for BiDi response")]
    Timeout,
    #[error("connection closed")]
    Closed,
}

#[derive(Debug, Clone)]
pub enum BiDiEvent {
    Load { context: String, url: String },
    DomContentLoaded { context: String, url: String },
    NavigationStarted { context: String, url: String },
    ContextDestroyed { context: String },
    ScriptMessage { channel: String, data: String, context: String },
    Raw { method: String, params: Value },
}

pub struct FirefoxBiDiClient {
    tx: mpsc::UnboundedSender<String>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, BiDiError>>>>>,
    next_id: AtomicU64,
    _task: tokio::task::JoinHandle<()>,
}

impl FirefoxBiDiClient {
    pub async fn connect(ws_url: &str) -> Result<(Self, mpsc::UnboundedReceiver<BiDiEvent>), BiDiError> {
        let (ws_stream, _) = connect_async(ws_url)
            .await
            .map_err(|e| BiDiError::Ws(e.to_string()))?;
        let (mut writer, mut reader) = ws_stream.split();

        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();
        let (evt_tx, evt_rx) = mpsc::unbounded_channel::<BiDiEvent>();
        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, BiDiError>>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let pending_reader = Arc::clone(&pending);

        let task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    Some(msg) = out_rx.recv() => {
                        if writer.send(Message::Text(msg.into())).await.is_err() {
                            break;
                        }
                    }
                    incoming = reader.next() => {
                        match incoming {
                            Some(Ok(Message::Text(text))) => {
                                handle_incoming_frame(&text, &pending_reader, &evt_tx).await;
                            }
                            Some(Ok(Message::Close(_))) | None | Some(Err(_)) => {
                                break;
                            }
                            _ => {}
                        }
                    }
                }
            }
            let mut map = pending_reader.lock().await;
            for (_, waiter) in map.drain() {
                let _ = waiter.send(Err(BiDiError::Closed));
            }
        });

        Ok((
            Self {
                tx: out_tx,
                pending,
                next_id: AtomicU64::new(1),
                _task: task,
            },
            evt_rx,
        ))
    }

    pub async fn send(&self, method: &str, params: Value) -> Result<Value, BiDiError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let payload = json!({
            "id": id,
            "method": method,
            "params": params
        });
        let (tx, rx) = oneshot::channel();
        {
            self.pending.lock().await.insert(id, tx);
        }
        self.tx
            .send(payload.to_string())
            .map_err(|_| BiDiError::Closed)?;
        match tokio::time::timeout(Duration::from_secs(15), rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err(BiDiError::Closed),
            Err(_) => {
                self.pending.lock().await.remove(&id);
                Err(BiDiError::Timeout)
            }
        }
    }

    pub async fn session_new(&self) -> Result<Value, BiDiError> {
        self.send("session.new", json!({ "capabilities": {} })).await
    }

    pub async fn subscribe_default_events(&self) -> Result<(), BiDiError> {
        let _ = self
            .send(
                "session.subscribe",
                json!({
                    "events": [
                        "browsingContext.load",
                        "browsingContext.domContentLoaded",
                        "browsingContext.navigationStarted",
                        "browsingContext.contextDestroyed",
                        "script.message"
                    ]
                }),
            )
            .await?;
        Ok(())
    }

    pub async fn get_tree(&self) -> Result<Vec<(String, String)>, BiDiError> {
        let res = self.send("browsingContext.getTree", json!({})).await?;
        let mut out = Vec::new();
        if let Some(arr) = res.get("contexts").and_then(|v| v.as_array()) {
            for c in arr {
                if let Some(id) = c.get("context").and_then(|v| v.as_str()) {
                    let url = c.get("url").and_then(|v| v.as_str()).unwrap_or("about:blank");
                    out.push((id.to_string(), url.to_string()));
                }
            }
        }
        Ok(out)
    }

    pub async fn create_user_context(&self) -> Result<String, BiDiError> {
        let res = self.send("browser.createUserContext", json!({})).await?;
        res.get("userContext")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| BiDiError::Protocol("missing userContext in createUserContext response".to_string()))
    }

    pub async fn remove_user_context(&self, user_context: &str) -> Result<(), BiDiError> {
        let _ = self
            .send("browser.removeUserContext", json!({ "userContext": user_context }))
            .await?;
        Ok(())
    }

    pub async fn create_context(&self) -> Result<String, BiDiError> {
        self.create_context_in(None).await
    }

    pub async fn create_context_in(&self, user_context: Option<&str>) -> Result<String, BiDiError> {
        let mut params = json!({ "type": "tab" });
        if let Some(uc) = user_context {
            params["userContext"] = json!(uc);
        }
        let res = self.send("browsingContext.create", params).await?;
        res.get("context")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| BiDiError::Protocol("missing context in create response".to_string()))
    }

    pub async fn eval_script(&self, context: &str, expression: &str) -> Result<Value, BiDiError> {
        self.send(
            "script.evaluate",
            json!({
                "expression": expression,
                "target": { "context": context },
                "awaitPromise": false
            }),
        )
        .await
    }

    pub async fn add_preload_script(
        &self,
        function_declaration: &str,
        channel: Option<&str>,
    ) -> Result<String, BiDiError> {
        let mut params = json!({ "functionDeclaration": function_declaration });
        if let Some(ch) = channel {
            params["arguments"] = json!([{
                "type": "channel",
                "value": { "channel": ch }
            }]);
        }
        let res = self.send("script.addPreloadScript", params).await?;
        Ok(res
            .get("script")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string())
    }

    pub async fn activate_context(&self, context: &str) -> Result<(), BiDiError> {
        let _ = self
            .send("browsingContext.activate", json!({ "context": context }))
            .await?;
        Ok(())
    }

    pub async fn navigate(&self, context: &str, url: &str, wait: &str) -> Result<String, BiDiError> {
        let res = self
            .send(
                "browsingContext.navigate",
                json!({
                    "context": context,
                    "url": url,
                    "wait": wait
                }),
            )
            .await?;
        Ok(res
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or(url)
            .to_string())
    }

    pub async fn reload(&self, context: &str) -> Result<(), BiDiError> {
        let _ = self
            .send("browsingContext.reload", json!({ "context": context, "wait": "none" }))
            .await?;
        Ok(())
    }

    pub async fn traverse_history(&self, context: &str, delta: i64) -> Result<(), BiDiError> {
        let _ = self
            .send(
                "browsingContext.traverseHistory",
                json!({ "context": context, "delta": delta }),
            )
            .await?;
        Ok(())
    }

    pub async fn close_context(&self, context: &str) -> Result<(), BiDiError> {
        let _ = self
            .send("browsingContext.close", json!({ "context": context }))
            .await?;
        Ok(())
    }

    pub async fn capture_screenshot(&self, context: &str) -> Result<Vec<u8>, BiDiError> {
        use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
        let res = self
            .send(
                "browsingContext.captureScreenshot",
                json!({ "context": context }),
            )
            .await?;
        let data = res
            .get("data")
            .and_then(|v| v.as_str())
            .ok_or_else(|| BiDiError::Protocol("missing screenshot data".to_string()))?;
        B64.decode(data)
            .map_err(|e| BiDiError::Protocol(format!("invalid screenshot base64: {e}")))
    }

    pub async fn eval_page_info(&self, context: &str) -> Result<(String, String, f64), BiDiError> {
        let res = self
            .send(
                "script.evaluate",
                json!({
                    "expression": "JSON.stringify({url: location.href, title: document.title || '', scrollY: window.scrollY || 0})",
                    "target": { "context": context },
                    "awaitPromise": false
                }),
            )
            .await?;
        let raw = res
            .pointer("/result/value")
            .and_then(|v| v.as_str())
            .unwrap_or("{}");
        let parsed: Value = serde_json::from_str(raw).unwrap_or_else(|_| json!({}));
        let url = parsed.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let title = parsed.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let scroll_y = parsed.get("scrollY").and_then(|v| v.as_f64()).unwrap_or(0.0);
        Ok((url, title, scroll_y))
    }

    pub async fn get_cookies(&self, domain_filter: Option<&str>) -> Result<Vec<PortableCookie>, BiDiError> {
        let mut params = json!({});
        if let Some(d) = domain_filter {
            params["filter"] = json!({ "domain": d });
        }
        let res = self.send("storage.getCookies", params).await?;
        let mut out = Vec::new();
        if let Some(arr) = res.get("cookies").and_then(|v| v.as_array()) {
            for c in arr {
                let name = c.get("name").and_then(|v| v.as_str()).unwrap_or_default().to_string();
                let value = c.pointer("/value/value").and_then(|v| v.as_str()).unwrap_or_default().to_string();
                let domain = c.get("domain").and_then(|v| v.as_str()).unwrap_or_default().to_string();
                if name.is_empty() || domain.is_empty() {
                    continue;
                }
                out.push(PortableCookie {
                    name,
                    value,
                    domain,
                    path: c.get("path").and_then(|v| v.as_str()).unwrap_or("/").to_string(),
                    expires_unix: c.get("expiry").and_then(|v| v.as_i64()),
                    is_secure: c.get("secure").and_then(|v| v.as_bool()).unwrap_or(false),
                    is_http_only: c.get("httpOnly").and_then(|v| v.as_bool()).unwrap_or(false),
                    same_site: c.get("sameSite").and_then(|v| v.as_str()).unwrap_or("lax").to_string(),
                });
            }
        }
        Ok(out)
    }

    pub async fn set_cookie(&self, cookie: &PortableCookie) -> Result<(), BiDiError> {
        let same_site = match cookie.same_site.to_ascii_lowercase().as_str() {
            "strict" => "strict",
            "none" => "none",
            _ => "lax",
        };
        let mut obj = json!({
            "name": cookie.name,
            "value": { "type": "string", "value": cookie.value },
            "domain": cookie.domain.trim_start_matches('.'),
            "path": if cookie.path.is_empty() { "/" } else { &cookie.path },
            "httpOnly": cookie.is_http_only,
            "secure": cookie.is_secure,
            "sameSite": same_site
        });
        if let Some(exp) = cookie.expires_unix
            && exp > 0
        {
            obj["expiry"] = json!(exp);
        }
        let _ = self.send("storage.setCookie", json!({ "cookie": obj })).await?;
        Ok(())
    }

    pub async fn install_web_extension(&self, archive_path: &str) -> Result<String, BiDiError> {
        let res = self
            .send(
                "webExtension.install",
                json!({
                    "extensionData": {
                        "type": "archivePath",
                        "path": archive_path
                    }
                }),
            )
            .await?;
        Ok(res
            .get("extension")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string())
    }

    pub async fn uninstall_web_extension(&self, ext_id: &str) -> Result<(), BiDiError> {
        let _ = self
            .send("webExtension.uninstall", json!({ "extension": ext_id }))
            .await?;
        Ok(())
    }

    pub async fn close_browser(&self) -> Result<(), BiDiError> {
        let _ = self.send("browser.close", json!({})).await;
        Ok(())
    }
}

impl Drop for FirefoxBiDiClient {
    fn drop(&mut self) {
        self._task.abort();
    }
}

async fn handle_incoming_frame(
    text: &str,
    pending: &Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, BiDiError>>>>>,
    evt_tx: &mpsc::UnboundedSender<BiDiEvent>,
) {
    let Ok(val) = serde_json::from_str::<Value>(text) else {
        return;
    };
    if let Some(id) = val.get("id").and_then(|v| v.as_u64()) {
        if let Some(waiter) = pending.lock().await.remove(&id) {
            if val.get("type").and_then(|v| v.as_str()) == Some("error") {
                let msg = val
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("BiDi error")
                    .to_string();
                let _ = waiter.send(Err(BiDiError::Protocol(msg)));
            } else {
                let result = val.get("result").cloned().unwrap_or_else(|| json!({}));
                let _ = waiter.send(Ok(result));
            }
        }
        return;
    }
    if let Some(method) = val.get("method").and_then(|v| v.as_str()) {
        let params = val.get("params").cloned().unwrap_or_else(|| json!({}));
        let ctx = params
            .get("context")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let url = params
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let event = match method {
            "browsingContext.load" => BiDiEvent::Load { context: ctx, url },
            "browsingContext.domContentLoaded" => BiDiEvent::DomContentLoaded { context: ctx, url },
            "browsingContext.navigationStarted" => BiDiEvent::NavigationStarted { context: ctx, url },
            "browsingContext.contextDestroyed" => BiDiEvent::ContextDestroyed { context: ctx },
            "script.message" => {
                let channel = params
                    .get("channel")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let source_ctx = params
                    .pointer("/source/context")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let data = params
                    .pointer("/data/value")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| {
                        params
                            .get("data")
                            .map(|v| v.to_string())
                            .unwrap_or_default()
                    });
                BiDiEvent::ScriptMessage {
                    channel,
                    data,
                    context: source_ctx,
                }
            }
            _ => BiDiEvent::Raw {
                method: method.to_string(),
                params,
            },
        };
        let _ = evt_tx.send(event);
    }
}
