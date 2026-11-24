//! Shared fakes for provider tests: a minimal form-reading HTTP peer and the browser's
//! visit to the loopback redirect.
use std::{collections::HashMap, error::Error, net::Ipv4Addr};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use url::Url;

/// Reads one HTTP request and returns its path and URL-encoded form body.
pub async fn read_form_request(
    stream: &mut TcpStream,
) -> Result<(String, HashMap<String, String>), Box<dyn Error>> {
    let mut received = Vec::new();
    let mut chunk = [0_u8; 2048];
    let (head_end, content_length) = loop {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            return Err("connection closed early".into());
        }
        received.extend_from_slice(&chunk[..read]);
        if let Some(position) = received.windows(4).position(|window| window == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&received[..position]).to_lowercase();
            let length = head
                .lines()
                .find_map(|line| line.strip_prefix("content-length:"))
                .and_then(|value| value.trim().parse::<usize>().ok())
                .unwrap_or(0);
            break (position + 4, length);
        }
    };
    while received.len() < head_end + content_length {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        received.extend_from_slice(&chunk[..read]);
    }
    let head = String::from_utf8_lossy(&received[..head_end]).into_owned();
    let path = head
        .split(' ')
        .nth(1)
        .ok_or("no request target")?
        .to_owned();
    let form = url::form_urlencoded::parse(&received[head_end..])
        .into_owned()
        .collect();
    Ok((path, form))
}

pub async fn visit(redirect_uri: &str, query: &str) -> Result<(), Box<dyn Error>> {
    let redirect = Url::parse(redirect_uri)?;
    let port = redirect.port().ok_or("redirect has no port")?;
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
    let host = redirect.host_str().ok_or("redirect has no host")?;
    let request = format!(
        "GET {}?{query} HTTP/1.1\r\nHost: {host}:{port}\r\n\r\n",
        redirect.path()
    );
    stream.write_all(request.as_bytes()).await?;
    let mut ignored = String::new();
    stream.read_to_string(&mut ignored).await?;
    Ok(())
}
