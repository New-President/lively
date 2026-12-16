//! The browser sign-in redirect (`RequestCodeAsync` and its callbacks).

use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::GalleryError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthProvider {
    Google,
    Github,
}

impl AuthProvider {
    /// The provider name stored with the tokens and sent to the server.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Google => "GOOGLE",
            Self::Github => "GITHUB",
        }
    }

    fn callback_path(self) -> &'static str {
        match self {
            Self::Google => "/signin-oidc",
            Self::Github => "/signin-oidc-github",
        }
    }
}

/// Listens on the loopback address only.
pub(crate) async fn bind(port: u16) -> io::Result<TcpListener> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut attempts = 0;
    loop {
        match TcpListener::bind(address).await {
            // A sign-in that was just replaced may still be closing its socket.
            Err(e) if e.kind() == io::ErrorKind::AddrInUse && attempts < 20 => {
                attempts += 1;
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            result => return result,
        }
    }
}

/// Serves until the browser comes back to `provider`'s redirect path.
///
/// Connections are handled side by side, because browsers open spare ones
/// that send nothing.
pub(crate) async fn wait_for_code(
    listener: TcpListener,
    provider: AuthProvider,
) -> Result<String, GalleryError> {
    let (sender, mut receiver) = mpsc::channel(1);
    // Dropping the set stops the connection tasks.
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let (stream, _) = accepted?;
                let sender = sender.clone();
                connections.spawn(async move {
                    let handled = tokio::time::timeout(
                        Duration::from_secs(10),
                        handle(stream, provider, sender),
                    );
                    if let Ok(Err(error)) = handled.await {
                        tracing::debug!("sign-in callback connection failed: {error}");
                    }
                });
            }
            Some(result) = receiver.recv() => return result,
            Some(_) = connections.join_next() => {}
        }
    }
}

async fn handle(
    mut stream: TcpStream,
    provider: AuthProvider,
    sender: mpsc::Sender<Result<String, GalleryError>>,
) -> io::Result<()> {
    let mut request = Vec::new();
    let mut buffer = [0u8; 2048];
    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
        let read = stream.read(&mut buffer).await?;
        if read == 0 || request.len() + read > 16 * 1024 {
            return Ok(());
        }
        request.extend_from_slice(&buffer[..read]);
    }

    let outcome = parse_callback(&String::from_utf8_lossy(&request), provider);
    let (status, body) = match &outcome {
        Some(Ok(_)) => ("200 OK", "Authenticated. You can close this window now"),
        Some(Err(_)) => ("200 OK", "Sign-in failed. You can close this window now"),
        None => ("404 Not Found", "Not found"),
    };
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).await?;
    stream.shutdown().await?;
    if let Some(outcome) = outcome {
        // A full or closed channel means an answer is already on its way.
        let _ = sender.try_send(outcome);
    }
    Ok(())
}

/// `None` when the request is not the redirect we wait for.
fn parse_callback(request: &str, provider: AuthProvider) -> Option<Result<String, GalleryError>> {
    let mut words = request.lines().next()?.split(' ');
    if words.next()? != "GET" {
        return None;
    }
    let target = words.next()?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != provider.callback_path() {
        return None;
    }
    let parameter = |name: &str| {
        query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| decode(value))
            .filter(|value| !value.is_empty())
    };
    Some(match parameter("code") {
        Some(code) => Ok(code),
        None => Err(GalleryError::LoginFailed(
            parameter("error").unwrap_or_else(|| "no authorisation code".into()),
        )),
    })
}

fn decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let escaped = (bytes[i] == b'%')
            .then(|| bytes.get(i + 1..i + 3))
            .flatten()
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escaped {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code_of(line: &str, provider: AuthProvider) -> Option<Result<String, String>> {
        parse_callback(line, provider).map(|r| r.map_err(|e| e.to_string()))
    }

    #[test]
    fn reads_the_code_from_the_redirect() {
        let line = "GET /signin-oidc?state=x&code=4%2F0Ab+c&scope=email HTTP/1.1\r\n\r\n";
        assert_eq!(
            code_of(line, AuthProvider::Google),
            Some(Ok("4/0Ab c".into()))
        );
        assert_eq!(code_of(line, AuthProvider::Github), None);
    }

    #[test]
    fn refused_sign_in_is_an_error_and_other_requests_are_ignored() {
        let refused = "GET /signin-oidc-github?error=access_denied HTTP/1.1\r\n\r\n";
        assert_eq!(
            code_of(refused, AuthProvider::Github),
            Some(Err("sign-in failed: access_denied".into()))
        );
        for other in [
            "GET /favicon.ico HTTP/1.1\r\n\r\n",
            "POST /signin-oidc-github?code=1 HTTP/1.1\r\n\r\n",
            "",
        ] {
            assert_eq!(code_of(other, AuthProvider::Github), None);
        }
    }
}
