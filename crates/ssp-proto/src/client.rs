//! The client side of the socket, used by the CLI and the desktop app.

use crate::{
    Call, ErrorCode, PROTOCOL_VERSION, ProtoError, RequestFrame, ResponseFrame, SecretText,
    frame::{self, FrameError, MAX_REQUEST_LEN, MAX_RESPONSE_LEN},
    types::{ClientKind, Hello},
};
use std::path::Path;
use tokio::net::UnixStream;

/// A connection to `sspd`. Requests are answered one at a time, in order.
pub struct Client {
    stream: UnixStream,
    next_id: u64,
    token: Option<SecretText>,
    broken: bool,
}

impl Client {
    /// Connects and introduces the client.
    ///
    /// Fails when the agent is not running, when the socket belongs to another user, or when the
    /// agent speaks another protocol version.
    pub async fn connect(path: &Path, kind: ClientKind) -> Result<Self, ProtoError> {
        let stream = UnixStream::connect(path)
            .await
            .map_err(|_| ProtoError::new(ErrorCode::Io, "the background agent is not running"))?;
        let peer = stream
            .peer_cred()
            .map_err(|_| ProtoError::new(ErrorCode::Io, "the agent could not be identified"))?;
        if peer.uid() != own_uid() {
            return Err(ProtoError::new(ErrorCode::Io, "the socket belongs to another user"));
        }

        let mut client = Self { stream, next_id: 1, token: None, broken: false };
        let welcome = client.call(Hello { client: kind, protocol: PROTOCOL_VERSION }).await?;
        if welcome.protocol != PROTOCOL_VERSION {
            return Err(ProtoError::new(
                ErrorCode::BadRequest,
                "the background agent is another version, restart it with \
                 systemctl --user restart sspd",
            ));
        }

        Ok(client)
    }

    /// Sends the session token with every later request.
    pub fn set_token(&mut self, token: Option<SecretText>) {
        self.token = token;
    }

    /// Whether the connection failed and cannot be used again.
    pub const fn is_broken(&self) -> bool {
        self.broken
    }

    /// Sends a request and waits for its answer.
    ///
    /// When the returned future is dropped early, the connection counts as broken, because the
    /// late answer would be taken for the next one.
    pub async fn call<C: Call>(&mut self, call: C) -> Result<C::Reply, ProtoError> {
        if self.broken {
            return Err(ProtoError::new(ErrorCode::Io, "the connection to the agent was lost"));
        }
        self.broken = true;

        let id = self.next_id;
        self.next_id += 1;
        let request = RequestFrame { id, token: self.token.clone(), request: call.into() };
        frame::write(&mut self.stream, &request, MAX_REQUEST_LEN).await.map_err(|error| {
            // Nothing was sent, so the connection is still good.
            self.broken = !matches!(error, FrameError::TooLarge);
            failed(error)
        })?;

        let response: ResponseFrame =
            frame::read(&mut self.stream, MAX_RESPONSE_LEN).await.map_err(failed)?;
        if response.id != id {
            return Err(unexpected());
        }
        self.broken = false;

        response.result.and_then(|response| C::reply(response).ok_or_else(unexpected))
    }
}

fn own_uid() -> u32 {
    ssp_core::files::own_uid()
}

fn unexpected() -> ProtoError {
    ProtoError::new(ErrorCode::Internal, "the agent gave an unexpected answer")
}

fn failed(error: FrameError) -> ProtoError {
    let code = match error {
        FrameError::TooLarge => ErrorCode::Invalid,
        FrameError::Malformed => ErrorCode::BadRequest,
        FrameError::Closed | FrameError::Io(_) => ErrorCode::Io,
    };

    ProtoError::new(code, error.to_string())
}
