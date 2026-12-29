use std::fmt;
use std::path::{Path, PathBuf};

use tokio::io::AsyncRead;

use super::http::local_failure;
use super::{CourierError, CourierErrorCode};
use crate::image_file::{ImageFile, ReadFailure};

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
pub struct CourierFile(ImageFile);

impl CourierFile {
    /// An image already in memory.
    pub fn bytes(bytes: impl Into<Vec<u8>>) -> Self {
        Self(ImageFile::bytes(bytes))
    }

    /// An image file on this computer. It is read when the call is sent. Its name is not sent.
    pub fn path(path: impl AsRef<Path>) -> Self {
        Self(ImageFile::path(path))
    }

    /// A stream, such as a `tokio::fs::File` or the body of a download. Reading stops past
    /// 9 MB.
    ///
    /// The whole stream is read before the call is sent, and the time limit (`timeout`)
    /// starts only after that. So a stream that stalls keeps the call waiting: put your own
    /// limit around it, for example with `tokio::time::timeout`.
    pub fn reader(reader: impl AsyncRead + Send + Unpin + 'static) -> Self {
        Self(ImageFile::reader(reader))
    }

    /// The whole file in memory, so that a retry sends the same bytes. O(bytes), and never
    /// more than 9 MB and one byte are held, however long the source is.
    pub(crate) async fn read(self, operation: &'static str) -> Result<Vec<u8>, CourierError> {
        self.0.read().await.map_err(|failure| match failure {
            ReadFailure::TooLarge => local_failure(
                operation,
                CourierErrorCode::UploadTooLarge,
                "The file is over 9 MB. It was not sent.",
                "Make it smaller and send it again.",
            ),
            // Only the kind of the problem: the path can say something about a person.
            ReadFailure::Unreadable(kind) => {
                CourierError::InvalidArgument(format!("the file could not be read ({kind:?})"))
            }
        })
    }
}

impl From<Vec<u8>> for CourierFile {
    fn from(bytes: Vec<u8>) -> Self {
        Self::bytes(bytes)
    }
}

impl From<PathBuf> for CourierFile {
    fn from(path: PathBuf) -> Self {
        Self(ImageFile::from(path))
    }
}

impl From<&Path> for CourierFile {
    fn from(path: &Path) -> Self {
        Self::path(path)
    }
}

impl fmt::Debug for CourierFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CourierFile({})", self.0.describe())
    }
}
