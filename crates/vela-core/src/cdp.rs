use crate::models::PortableCookie;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use thiserror::Error;
use tokio::sync::{Mutex, mpsc, oneshot};
use tokio_tungstenite::{connect_async, tungstenite::Message};

#[derive(Debug, Error)]
pub enum CdpError {
    #[error("websocket error: {0}")]
    Ws(String),
    #[error("protocol error: {0}")]
    Protocol(String),
    #[error("timeout")]
    Timeout,
    #[error("closed")]
    Closed,
}

/// Chrome DevTools Protocol client used for macOS/Linux native Chrome/Chromium Core
/// (and cross-OS automation/cookie sync).
pub struct CdpChromeClient {
    tx: mpsc::UnboundedSender<String>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, CdpError>>>>>,
    next_id: AtomicU64,
    _task: tokio::task::JoinHandle<()>,
}

impl CdpChromeClient {
    pub async fn connect(ws_url: &str) -> Result<Self, CdpError> {
        let (ws, _) = connect_async(ws_url)
            .await
            .map_err(|e| CdpError::Ws(e.to_string()))?;
        let (mut writer, mut reader) = ws.split();
        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();
        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, CdpError>>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let p_clone = Arc::clone(&pending);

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
                                if let Ok(v) = serde_json::from_str::<Value>(&text)
                                    && let Some(id) = v.get("id").and_then(|i| i.as_u64())
                                    && let Some(w) = p_clone.lock().await.remove(&id)
                                {
                                    if let Some(err) = v.get("error") {
                                        let _ = w.send(Err(CdpError::Protocol(err.to_string())));
                                    } else {
                                        let _ = w.send(Ok(v.get("result").cloned().unwrap_or_else(|| json!({}))));
                                    }
                                }
                            }
                            Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                            _ => {}
                        }
                    }
                }
            }
            for (_, w) in p_clone.lock().await.drain() {
                let _ = w.send(Err(CdpError::Closed));
            }
        });

        Ok(Self {
            tx: out_tx,
            pending,
            next_id: AtomicU64::new(1),
            _task: task,
        })
    }

    pub async fn send(
        &self,
        method: &str,
        params: Value,
        session_id: Option<&str>,
    ) -> Result<Value, CdpError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut msg = json!({ "id": id, "method": method, "params": params });
        if let Some(sid) = session_id {
            msg["sessionId"] = json!(sid);
        }
        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert(id, tx);
        self.tx.send(msg.to_string()).map_err(|_| CdpError::Closed)?;
        match tokio::time::timeout(Duration::from_secs(12), rx).await {
            Ok(Ok(r)) => r,
            Ok(Err(_)) => Err(CdpError::Closed),
            Err(_) => {
                self.pending.lock().await.remove(&id);
                Err(CdpError::Timeout)
            }
        }
    }

    pub async fn create_target(&self, url: &str) -> Result<String, CdpError> {
        let r = self
            .send("Target.createTarget", json!({ "url": url }), None)
            .await?;
        r.get("targetId")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| CdpError::Protocol("missing targetId".to_string()))
    }

    pub async fn close_target(&self, target_id: &str) -> Result<(), CdpError> {
        let _ = self
            .send("Target.closeTarget", json!({ "targetId": target_id }), None)
            .await?;
        Ok(())
    }

    pub async fn activate_target(&self, target_id: &str) -> Result<(), CdpError> {
        let _ = self
            .send("Target.activateTarget", json!({ "targetId": target_id }), None)
            .await?;
        Ok(())
    }

    pub async fn attach_target(&self, target_id: &str) -> Result<String, CdpError> {
        let r = self
            .send(
                "Target.attachToTarget",
                json!({ "targetId": target_id, "flatten": true }),
                None,
            )
            .await?;
        r.get("sessionId")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| CdpError::Protocol("missing sessionId".to_string()))
    }

    pub async fn navigate(&self, session_id: &str, url: &str) -> Result<(), CdpError> {
        let _ = self
            .send("Page.navigate", json!({ "url": url }), Some(session_id))
            .await?;
        Ok(())
    }

    pub async fn set_cookies(&self, session_id: &str, cookies: &[PortableCookie]) -> Result<(), CdpError> {
        let list: Vec<Value> = cookies
            .iter()
            .map(|c| {
                let mut o = json!({
                    "name": c.name,
                    "value": c.value,
                    "domain": c.domain,
                    "path": if c.path.is_empty() { "/" } else { &c.path },
                    "secure": c.is_secure,
                    "httpOnly": c.is_http_only,
                });
                if let Some(exp) = c.expires_unix
                    && exp > 0
                {
                    o["expires"] = json!(exp as f64);
                }
                o
            })
            .collect();
        let _ = self
            .send("Network.setCookies", json!({ "cookies": list }), Some(session_id))
            .await?;
        Ok(())
    }

    pub async fn close_browser(&self) -> Result<(), CdpError> {
        let _ = self.send("Browser.close", json!({}), None).await;
        Ok(())
    }
}

impl Drop for CdpChromeClient {
    fn drop(&mut self) {
        self._task.abort();
    }
}
