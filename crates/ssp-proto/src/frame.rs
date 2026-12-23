//! Framing: a 4-byte big-endian length, then that many bytes of JSON.

use serde::{Serialize, de::DeserializeOwned};
use ssp_core::secret::to_secret_json;
use std::io;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use zeroize::Zeroizing;

/// The largest request the agent reads.
pub const MAX_REQUEST_LEN: usize = 1024 * 1024;
/// The largest answer a client reads. A list of many thousand items has to fit.
pub const MAX_RESPONSE_LEN: usize = 32 * 1024 * 1024;

/// Why a frame could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    /// The other side closed the connection between two frames.
    #[error("the connection was closed")]
    Closed,
    /// The frame is larger than allowed.
    #[error("the message is larger than allowed")]
    TooLarge,
    /// The frame is not the expected JSON. What it held is not repeated.
    #[error("the message is not understood")]
    Malformed,
    /// The connection failed.
    #[error("the connection failed: {0}")]
    Io(#[from] io::Error),
}

/// Reads one frame of at most `limit` bytes. The buffer is wiped afterwards.
pub async fn read<T: DeserializeOwned>(
    stream: &mut (impl AsyncRead + Unpin),
    limit: usize,
) -> Result<T, FrameError> {
    let mut length = [0; 4];
    match stream.read_exact(&mut length).await {
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {
            return Err(FrameError::Closed);
        }
        result => result?,
    };
    let length = usize::try_from(u32::from_be_bytes(length)).map_err(|_| FrameError::TooLarge)?;
    if length > limit {
        return Err(FrameError::TooLarge);
    }

    let mut data = Zeroizing::new(vec![0; length]);
    stream.read_exact(&mut data).await?;

    serde_json::from_slice(&data).map_err(|_| FrameError::Malformed)
}

/// Writes one frame of at most `limit` bytes. The buffer is wiped afterwards.
pub async fn write<T: Serialize>(
    stream: &mut (impl AsyncWrite + Unpin),
    message: &T,
    limit: usize,
) -> Result<(), FrameError> {
    let data = to_secret_json(message).map_err(|_| FrameError::Malformed)?;
    if data.len() > limit {
        return Err(FrameError::TooLarge);
    }
    let length = u32::try_from(data.len()).map_err(|_| FrameError::TooLarge)?;

    stream.write_all(&length.to_be_bytes()).await?;
    stream.write_all(&data).await?;
    stream.flush().await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_oversized_length_is_refused_before_any_memory_is_used() {
        let mut stream: &[u8] = &[0xff, 0xff, 0xff, 0xff, b'{'];
        let result = read::<String>(&mut stream, MAX_REQUEST_LEN).await;
        assert!(matches!(result, Err(FrameError::TooLarge)));
    }

    #[tokio::test]
    async fn a_frame_reads_back_and_errors_do_not_quote_it() {
        let mut wire = Vec::new();
        write(&mut wire, &"invented", 100).await.unwrap();
        assert_eq!(read::<String>(&mut wire.as_slice(), 100).await.unwrap(), "invented");

        let error = read::<u32>(&mut wire.as_slice(), 100).await.unwrap_err();
        assert!(!error.to_string().contains("invented"));
        assert!(write(&mut Vec::new(), &"x".repeat(200), 100).await.is_err());
    }
}
