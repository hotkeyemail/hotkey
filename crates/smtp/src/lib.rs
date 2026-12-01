//! SMTP client for sending mail and APPEND to Sent folder.
//!
//! This crate provides a low-level SMTP implementation for the IMAP/SMTP adapter.
//! It handles TLS connections, authentication, and the SMTP DATA command for
//! submitting RFC 5322 messages.

use std::{fmt, num::NonZeroU16, time::Duration};

use hotkey_engine::provider::{ProviderError, SendOutcome};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_native_tls::{TlsConnector, TlsStream};
use tokio_native_tls::native_tls::{Certificate, TlsConnector as NativeTlsConnector};
use base64::Engine as _;

const SETUP_TIMEOUT: Duration = Duration::from_secs(30);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(60);
const DATA_TERMINATOR: &[u8] = b"\r\n.\r\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Security {
    ImplicitTls,
    StartTls,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerSettings {
    pub host: String,
    pub port: NonZeroU16,
    pub security: Security,
    pub extra_root_certificate: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credentials {
    pub username: String,
    pub password: String,
}

#[derive(Debug)]
pub struct SmtpConnection {
    reader: BufReader<TlsStream<TcpStream>>,
    host: String,
    capabilities: Vec<String>,
}

impl SmtpConnection {
    pub async fn connect(
        server: &ServerSettings,
        credentials: &Credentials,
    ) -> Result<Self, SmtpError> {
        timeout(SETUP_TIMEOUT, Self::establish(server, credentials))
            .await
            .map_err(|_| SmtpError::TimedOut)?
    }

    async fn establish(
        server: &ServerSettings,
        credentials: &Credentials,
    ) -> Result<Self, SmtpError> {
        let connector = connector(server)?;
        let tcp = TcpStream::connect((server.host.as_str(), server.port.get()))
            .await
            .map_err(|_| SmtpError::Unreachable)?;

        let mut reader = match server.security {
            Security::ImplicitTls => {
                let stream = connector.connect(&server.host, tcp).await?;
                BufReader::new(stream)
            }
            Security::StartTls => {
                let mut plaintext_reader = BufReader::new(tcp);
                read_greeting_plain(&mut plaintext_reader).await?;
                // For STARTTLS, write to the underlying stream via get_mut()
                send_command(plaintext_reader.get_mut(), "STARTTLS").await?;
                let response = read_response_plain(&mut plaintext_reader).await?;
                if !response.starts_with("220") {
                    return Err(SmtpError::StartTlsUnavailable);
                }
                let stream = connector.connect(&server.host, plaintext_reader.into_inner()).await?;
                BufReader::new(stream)
            }
        };

        read_greeting(&mut reader).await?;
        let capabilities = ehlo(&mut reader, &server.host).await?;

        // Authenticate
        authenticate(&mut reader, credentials, &capabilities).await?;

        Ok(Self {
            reader,
            host: server.host.clone(),
            capabilities,
        })
    }

    fn reader(&mut self) -> &mut BufReader<TlsStream<TcpStream>> {
        &mut self.reader
    }

    fn stream(&mut self) -> &mut TlsStream<TcpStream> {
        self.reader.get_mut()
    }

    pub async fn send_message(&mut self, message: &[u8]) -> Result<SendOutcome, SmtpError> {
        // MAIL FROM
        let mail_from = extract_mail_from(message)?;
        send_command(self.stream(), &format!("MAIL FROM:<{mail_from}>")).await?;
        let response = read_response(self.reader()).await?;
        if !response.starts_with("250") {
            return Err(SmtpError::from_response("MAIL FROM", response));
        }

        // RCPT TO - for now we'll extract recipients from the message
        // In a real implementation, this would be passed separately
        let recipients = extract_recipients(message)?;
        for rcpt in recipients {
            send_command(self.stream(), &format!("RCPT TO:<{rcpt}>")).await?;
            let response = read_response(self.reader()).await?;
            if !response.starts_with("250") && !response.starts_with("251") {
                return Err(SmtpError::from_response("RCPT TO", response));
            }
        }

        // DATA
        send_command(self.stream(), "DATA").await?;
        let response = read_response(self.reader()).await?;
        if !response.starts_with("354") {
            return Err(SmtpError::from_response("DATA", response));
        }

        // Send message data with timeout
        timeout(COMMAND_TIMEOUT, async {
            self.stream().write_all(message).await?;
            self.stream().write_all(DATA_TERMINATOR).await?;
            self.stream().flush().await?;
            Ok::<_, tokio::io::Error>(())
        })
        .await
        .map_err(|_| SmtpError::TimedOut)??;

        let response = read_response(self.reader()).await?;
        if !response.starts_with("250") {
            return Err(SmtpError::from_response("DATA", response));
        }

        // Extract message ID from response if present (some servers return it)
        // For now, return Accepted with no location
        Ok(SendOutcome::Accepted { location: None })
    }

    pub async fn quit(mut self) -> Result<(), SmtpError> {
        let _ = send_command(self.stream(), "QUIT").await;
        let _ = read_response(self.reader()).await;
        Ok(())
    }
}

fn connector(server: &ServerSettings) -> Result<TlsConnector, SmtpError> {
    let mut builder = NativeTlsConnector::builder();
    builder.min_protocol_version(Some(tokio_native_tls::native_tls::Protocol::Tlsv12));
    if let Some(pem) = &server.extra_root_certificate {
        builder.add_root_certificate(
            Certificate::from_pem(pem).map_err(|_| SmtpError::UntrustedConnection)?,
        );
    }
    builder
        .build()
        .map(TlsConnector::from)
        .map_err(|_| SmtpError::UntrustedConnection)
}

async fn read_greeting(reader: &mut BufReader<TlsStream<TcpStream>>) -> Result<(), SmtpError> {
    let response = read_response(reader).await?;
    if !response.starts_with("220") {
        return Err(SmtpError::Protocol);
    }
    Ok(())
}

async fn read_greeting_plain(reader: &mut BufReader<TcpStream>) -> Result<(), SmtpError> {
    let response = read_response_plain(reader).await?;
    if !response.starts_with("220") {
        return Err(SmtpError::Protocol);
    }
    Ok(())
}

async fn ehlo(
    reader: &mut BufReader<TlsStream<TcpStream>>,
    host: &str,
) -> Result<Vec<String>, SmtpError> {
    send_command(reader.get_mut(), &format!("EHLO {host}")).await?;
    let mut capabilities = Vec::new();
    loop {
        let response = read_response(reader).await?;
        if response.starts_with("250") {
            if let Some(cap) = response.strip_prefix("250-") {
                capabilities.push(cap.to_owned());
            } else if let Some(cap) = response.strip_prefix("250 ") {
                capabilities.push(cap.to_owned());
                break;
            }
        } else {
            return Err(SmtpError::Protocol);
        }
    }
    Ok(capabilities)
}

async fn authenticate(
    reader: &mut BufReader<TlsStream<TcpStream>>,
    credentials: &Credentials,
    capabilities: &[String],
) -> Result<(), SmtpError> {
    // Check for AUTH PLAIN or AUTH LOGIN
    let has_plain = capabilities.iter().any(|c| c.starts_with("AUTH") && c.contains("PLAIN"));
    let has_login = capabilities.iter().any(|c| c.starts_with("AUTH") && c.contains("LOGIN"));

    if has_plain {
        let auth_string = format!(
            "\0{}\0{}",
            credentials.username, credentials.password
        );
        let encoded = base64::engine::general_purpose::STANDARD.encode(auth_string);
        send_command(reader.get_mut(), &format!("AUTH PLAIN {encoded}")).await?;
        let response = read_response(reader).await?;
        if !response.starts_with("235") {
            return Err(SmtpError::AuthenticationRejected);
        }
    } else if has_login {
        send_command(reader.get_mut(), "AUTH LOGIN").await?;
        let response = read_response(reader).await?;
        if !response.starts_with("334") {
            return Err(SmtpError::Protocol);
        }
        let encoded_user = base64::engine::general_purpose::STANDARD.encode(&credentials.username);
        send_command(reader.get_mut(), &encoded_user).await?;
        let response = read_response(reader).await?;
        if !response.starts_with("334") {
            return Err(SmtpError::Protocol);
        }
        let encoded_pass = base64::engine::general_purpose::STANDARD.encode(&credentials.password);
        send_command(reader.get_mut(), &encoded_pass).await?;
        let response = read_response(reader).await?;
        if !response.starts_with("235") {
            return Err(SmtpError::AuthenticationRejected);
        }
    } else {
        return Err(SmtpError::AuthUnavailable);
    }
    Ok(())
}

async fn send_command<S>(
    stream: &mut S,
    command: &str,
) -> Result<(), tokio::io::Error>
where
    S: AsyncWriteExt + Unpin,
{
    stream.write_all(command.as_bytes()).await?;
    stream.write_all(b"\r\n").await?;
    stream.flush().await
}

async fn read_response(
    stream: &mut BufReader<TlsStream<TcpStream>>,
) -> Result<String, SmtpError> {
    let mut line = String::new();
    let bytes = stream
        .read_line(&mut line)
        .await
        .map_err(|_| SmtpError::ConnectionLost)?;
    if bytes == 0 {
        return Err(SmtpError::ConnectionLost);
    }
    Ok(line.trim_end().to_owned())
}

async fn read_response_plain(
    stream: &mut BufReader<TcpStream>,
) -> Result<String, SmtpError> {
    let mut line = String::new();
    let bytes = stream
        .read_line(&mut line)
        .await
        .map_err(|_| SmtpError::ConnectionLost)?;
    if bytes == 0 {
        return Err(SmtpError::ConnectionLost);
    }
    Ok(line.trim_end().to_owned())
}

fn extract_mail_from(message: &[u8]) -> Result<String, SmtpError> {
    // Parse the message to find the From header
    // This is a simplified implementation
    let message_str = std::str::from_utf8(message).map_err(|_| SmtpError::Protocol)?;
    for line in message_str.lines() {
        if let Some(from) = line.strip_prefix("From:") {
            // Extract email address from "Name <email@domain>" or just "email@domain"
            let from = from.trim();
            if let Some(start) = from.find('<') {
                if let Some(end) = from.find('>') {
                    return Ok(from[start + 1..end].to_owned());
                }
            }
            return Ok(from.to_owned());
        }
        if line.is_empty() {
            break; // End of headers
        }
    }
    Err(SmtpError::Protocol)
}

fn extract_recipients(message: &[u8]) -> Result<Vec<String>, SmtpError> {
    let message_str = std::str::from_utf8(message).map_err(|_| SmtpError::Protocol)?;
    let mut recipients = Vec::new();
    for line in message_str.lines() {
        let line = line.trim();
        if let Some(to) = line.strip_prefix("To:") {
            recipients.extend(parse_address_list(to));
        } else if let Some(cc) = line.strip_prefix("Cc:") {
            recipients.extend(parse_address_list(cc));
        } else if let Some(bcc) = line.strip_prefix("Bcc:") {
            recipients.extend(parse_address_list(bcc));
        }
        if line.is_empty() {
            break;
        }
    }
    if recipients.is_empty() {
        return Err(SmtpError::Protocol);
    }
    Ok(recipients)
}

fn parse_address_list(list: &str) -> Vec<String> {
    list.split(',')
        .map(|s| s.trim())
        .filter_map(|s| {
            if let Some(start) = s.find('<') {
                if let Some(end) = s.find('>') {
                    Some(s[start + 1..end].to_owned())
                } else {
                    Some(s.to_owned())
                }
            } else {
                Some(s.to_owned())
            }
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmtpError {
    Unreachable,
    TimedOut,
    UntrustedConnection,
    StartTlsUnavailable,
    AuthUnavailable,
    AuthenticationRejected,
    Protocol,
    ConnectionLost,
}

impl SmtpError {
    fn from_response(command: &str, response: String) -> Self {
        tracing::warn!(command, response, "SMTP command failed");
        SmtpError::Protocol
    }
}

impl From<std::io::Error> for SmtpError {
    fn from(_: std::io::Error) -> Self {
        SmtpError::ConnectionLost
    }
}

impl From<tokio::time::error::Elapsed> for SmtpError {
    fn from(_: tokio::time::error::Elapsed) -> Self {
        SmtpError::TimedOut
    }
}

impl From<tokio_native_tls::native_tls::Error> for SmtpError {
    fn from(_: tokio_native_tls::native_tls::Error) -> Self {
        SmtpError::UntrustedConnection
    }
}

impl fmt::Display for SmtpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unreachable => "cannot reach SMTP server",
            Self::TimedOut => "SMTP operation timed out",
            Self::UntrustedConnection => "server certificate is not trusted",
            Self::StartTlsUnavailable => "STARTTLS not available or failed",
            Self::AuthUnavailable => "no supported authentication method",
            Self::AuthenticationRejected => "authentication rejected",
            Self::Protocol => "SMTP protocol error",
            Self::ConnectionLost => "connection lost",
        })
    }
}

impl std::error::Error for SmtpError {}

impl From<SmtpError> for ProviderError {
    fn from(error: SmtpError) -> Self {
        match error {
            SmtpError::AuthenticationRejected => ProviderError::AuthorizationRejected,
            SmtpError::Unreachable | SmtpError::TimedOut | SmtpError::ConnectionLost => {
                ProviderError::Temporary
            }
            SmtpError::UntrustedConnection
            | SmtpError::StartTlsUnavailable
            | SmtpError::AuthUnavailable
            | SmtpError::Protocol => ProviderError::Failed,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::num::NonZeroU16;

    #[test]
    fn test_extract_mail_from() {
        let msg = b"From: Test User <test@example.com>\r\nTo: recipient@example.com\r\nSubject: Test\r\n\r\nBody";
        assert_eq!(extract_mail_from(msg).unwrap(), "test@example.com");

        let msg = b"From: test@example.com\r\nTo: recipient@example.com\r\nSubject: Test\r\n\r\nBody";
        assert_eq!(extract_mail_from(msg).unwrap(), "test@example.com");
    }

    #[test]
    fn test_extract_recipients() {
        let msg = b"From: sender@example.com\r\nTo: recipient1@example.com, recipient2@example.com\r\nCc: cc@example.com\r\nSubject: Test\r\n\r\nBody";
        let recipients = extract_recipients(msg).unwrap();
        assert_eq!(recipients.len(), 3);
        assert!(recipients.contains(&"recipient1@example.com".to_owned()));
        assert!(recipients.contains(&"recipient2@example.com".to_owned()));
        assert!(recipients.contains(&"cc@example.com".to_owned()));
    }

    #[test]
    fn test_parse_address_list() {
        let addrs = parse_address_list("user1@example.com, User Two <user2@example.com>");
        assert_eq!(addrs.len(), 2);
        assert!(addrs.contains(&"user1@example.com".to_owned()));
        assert!(addrs.contains(&"user2@example.com".to_owned()));
    }

    #[test]
    fn test_security_enum() {
        assert_eq!(Security::ImplicitTls as u8, 0);
        assert_eq!(Security::StartTls as u8, 1);
    }
}