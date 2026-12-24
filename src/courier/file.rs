use std::fmt;
use std::future::poll_fn;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::pin::Pin;

use tokio::io::{AsyncRead, ReadBuf};

use super::http::local_failure;
use super::{CourierError, CourierErrorCode};

const MAX_BYTES: usize = 9 * 1024 * 1024;

/// An image to upload: JPG, PNG, WebP or AVIF, up to 9 MB.
///
/// A path is only ever a [`Path`] or [`PathBuf`], never a plain string: a text that came from
/// somebody else must not be able to read a file of your server.
///
/// ```
/// use std::path::Path;
/// use waysdrop::courier::CourierFile;
///
/// let from_memory = CourierFile::bytes(vec![0xff, 0xd8, 0xff]);
/// let from_disk = CourierFile::path(Path::new("handover.jpg"));
/// ```
pub struct CourierFile(Source);

enum Source {
    Bytes(Vec<u8>),
    Path(PathBuf),
    Reader(Box<dyn AsyncRead + Send + Unpin>),
}

impl CourierFile {
    /// An image already in memory.
    pub fn bytes(bytes: impl Into<Vec<u8>>) -> Self {
        Self(Source::Bytes(bytes.into()))
    }

    /// An image file on this computer. It is read when the call is sent. Its name is not sent.
    pub fn path(path: impl AsRef<Path>) -> Self {
        Self(Source::Path(path.as_ref().to_owned()))
    }

    /// A stream, such as a `tokio::fs::File` or the body of a download. Reading stops past
    /// 9 MB.
    ///
    /// The whole stream is read before the call is sent, and the time limit (`timeout`)
    /// starts only after that. So a stream that stalls keeps the call waiting: put your own
    /// limit around it, for example with `tokio::time::timeout`.
    pub fn reader(reader: impl AsyncRead + Send + Unpin + 'static) -> Self {
        Self(Source::Reader(Box::new(reader)))
    }

    /// The whole file in memory, so that a retry sends the same bytes. O(bytes), and never
    /// more than 9 MB and one byte are held, however long the source is.
    pub(crate) async fn read(self, operation: &'static str) -> Result<Vec<u8>, CourierError> {
        let bytes = match self.0 {
            Source::Bytes(bytes) => bytes,
            Source::Path(path) => tokio::task::spawn_blocking(move || {
                let mut bytes = Vec::new();
                std::fs::File::open(path)?
                    .take(MAX_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)?;
                Ok::<_, std::io::Error>(bytes)
            })
            .await
            .map_err(|_| unreadable(std::io::ErrorKind::Interrupted))?
            .map_err(|error| unreadable(error.kind()))?,
            Source::Reader(mut reader) => {
                let mut bytes = Vec::new();
                let mut chunk = vec![0u8; 64 * 1024];
                while bytes.len() <= MAX_BYTES {
                    let room = chunk.len().min(MAX_BYTES + 1 - bytes.len());
                    let mut buffer = ReadBuf::new(&mut chunk[..room]);
                    poll_fn(|context| Pin::new(&mut reader).poll_read(context, &mut buffer))
                        .await
                        .map_err(|error| unreadable(error.kind()))?;
                    if buffer.filled().is_empty() {
                        break;
                    }
                    bytes.extend_from_slice(buffer.filled());
                }
                bytes
            }
        };
        if bytes.len() > MAX_BYTES {
            return Err(local_failure(
                operation,
                CourierErrorCode::UploadTooLarge,
                "The file is over 9 MB. It was not sent.",
                "Make it smaller and send it again.",
            ));
        }
        Ok(bytes)
    }
}

/// Only the kind of the problem: the path can say something about a person.
fn unreadable(kind: std::io::ErrorKind) -> CourierError {
    CourierError::InvalidArgument(format!("the file could not be read ({kind:?})"))
}

impl From<Vec<u8>> for CourierFile {
    fn from(bytes: Vec<u8>) -> Self {
        Self::bytes(bytes)
    }
}

impl From<PathBuf> for CourierFile {
    fn from(path: PathBuf) -> Self {
        Self(Source::Path(path))
    }
}

impl From<&Path> for CourierFile {
    fn from(path: &Path) -> Self {
        Self::path(path)
    }
}

impl fmt::Debug for CourierFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Source::Bytes(bytes) => write!(f, "CourierFile({} bytes)", bytes.len()),
            Source::Path(_) => f.write_str("CourierFile(path)"),
            Source::Reader(_) => f.write_str("CourierFile(reader)"),
        }
    }
}
