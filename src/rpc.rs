use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::{fs, io::Read, path::PathBuf, time::Duration};
use url::Url;

pub enum Credentials {
    Cookie(PathBuf),
    Login(String, String),
}

pub struct Rpc {
    url: Url,
    credentials: Credentials,
    agent: ureq::Agent,
}

impl Rpc {
    pub fn new(url: Url, credentials: Credentials) -> Result<Self> {
        ensure!(
            matches!(url.scheme(), "http" | "https") && url.host_str().is_some(),
            "invalid RPC endpoint"
        );
        ensure!(
            url.username().is_empty() && url.password().is_none(),
            "use the cookie or BTC_RPC_USER and BTC_RPC_PASSWORD for RPC credentials"
        );
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(8))
            .redirects(0)
            .build();
        Ok(Self {
            url,
            credentials,
            agent,
        })
    }

    pub fn call<T: DeserializeOwned>(&self, method: &str, params: Value) -> Result<T> {
        // Core replaces its cookie on restart. Read it for each request.
        let login = match &self.credentials {
            Credentials::Cookie(path) => fs::read_to_string(path)
                .with_context(|| format!("reading RPC cookie {}", path.display()))?
                .trim()
                .to_owned(),
            Credentials::Login(user, password) => format!("{user}:{password}"),
        };
        let auth = format!("Basic {}", STANDARD.encode(login));
        let reply = self
            .agent
            .post(self.url.as_str())
            .set("Authorization", &auth)
            .send_json(
                json!({"jsonrpc":"1.0","id":"btc-mining-lite","method":method,"params":params}),
            );
        let response = match reply {
            Ok(r) => r,
            Err(ureq::Error::Status(401 | 403, _)) => bail!("RPC authentication denied"),
            // Core returns a JSON-RPC error envelope with HTTP 500.
            Err(ureq::Error::Status(_, r)) => r,
            Err(ureq::Error::Transport(e)) => bail!("RPC connection failed: {e}"),
        };
        let mut body: Value = serde_json::from_reader(response.into_reader().take(64 << 20))
            .context("invalid RPC response")?;
        if let Some(error) = body.get("error").filter(|v| !v.is_null()) {
            bail!(
                "{method}: {}",
                error
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("RPC error")
            );
        }
        let result = body.get_mut("result").context("missing RPC result")?.take();
        serde_json::from_value(result).with_context(|| format!("invalid {method} result"))
    }
}
