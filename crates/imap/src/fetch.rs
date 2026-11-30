use std::{cmp::Ordering, fmt::Debug, num::NonZeroU32};

use async_imap::{
    Session,
    imap_proto::{AttributeValue, MessageSection, Response, SectionPath, Status},
};
use tokio::io::{AsyncRead, AsyncWrite};

use crate::{ImapError, snapshot::examine_uid_validity};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageContent {
    Headers,
    Raw,
}

impl MessageContent {
    fn request(self) -> &'static str {
        match self {
            Self::Headers => "BODY.PEEK[HEADER]",
            Self::Raw => "BODY.PEEK[]",
        }
    }

    fn section(self) -> Option<SectionPath> {
        match self {
            Self::Headers => Some(SectionPath::Full(MessageSection::Header)),
            Self::Raw => None,
        }
    }
}

pub(crate) async fn read<T>(
    session: &mut Session<T>,
    mailbox: &str,
    uid_validity: NonZeroU32,
    uid: NonZeroU32,
    content: MessageContent,
) -> Result<Vec<u8>, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    if examine_uid_validity(session, mailbox).await? != uid_validity {
        return Err(ImapError::UidValidityChanged);
    }
    let request = session
        .run_command(format!("UID FETCH {uid} (UID {})", content.request()))
        .await
        .map_err(|error| ImapError::from_session(&error))?;
    let section = content.section();
    let mut matching_sequence = None;
    let mut bytes = None;
    loop {
        let response = session
            .read_response()
            .await
            .map_err(|_| ImapError::ConnectionLost)?
            .ok_or(ImapError::ConnectionLost)?;
        match response.parsed() {
            Response::Fetch(sequence, attributes)
                if attributes.contains(&AttributeValue::Uid(uid.get())) =>
            {
                matching_sequence = Some(*sequence);
                for attribute in attributes {
                    if let AttributeValue::BodySection {
                        section: returned,
                        index: None,
                        data: Some(data),
                    } = attribute
                        && *returned == section
                    {
                        if bytes.is_some() {
                            return Err(ImapError::Protocol);
                        }
                        bytes = Some(data.to_vec());
                    }
                }
            }
            Response::Expunge(expunged) => {
                if let Some(sequence) = matching_sequence {
                    match sequence.cmp(expunged) {
                        Ordering::Equal => {
                            matching_sequence = None;
                            bytes = None;
                        }
                        Ordering::Greater => matching_sequence = Some(sequence - 1),
                        Ordering::Less => {}
                    }
                }
            }
            Response::Done { tag, status, .. } if *tag == request && *status == Status::Ok => {
                return bytes.ok_or(if matching_sequence.is_some() {
                    ImapError::Protocol
                } else {
                    ImapError::MessageMissing
                });
            }
            Response::Done { .. } => return Err(ImapError::Protocol),
            Response::Data {
                status: Status::Bye,
                ..
            } => return Err(ImapError::ConnectionLost),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
