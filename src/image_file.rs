//! Images the SDK uploads: reading them, and `upload_images` of the Partner API.

use std::fmt;
use std::future::poll_fn;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::pin::Pin;

use serde::{Deserialize, Deserializer};
use tokio::io::{AsyncRead, ReadBuf};

use crate::error::WaysdropError;

/// The largest image the API takes: 9 MB.
const MAX_BYTES: usize = 9 * 1024 * 1024;
const MAX_IMAGES: usize = 7;
/// How far the server reads for the file's own type.
const HEADER_BYTES: usize = 4096;

/// An image to upload with [`crate::WaysdropClient::upload_images`]: JPG, PNG, WebP, GIF or
/// AVIF, up to 9 MB.
///
/// A path is only ever a [`Path`] or [`PathBuf`], never a plain string: a text that came from
/// somebody else must not be able to read a file of your server.
pub struct ImageFile(Source);

enum Source {
    Bytes(Vec<u8>),
    Path(PathBuf),
    Reader(Box<dyn AsyncRead + Send + Unpin>),
}

/// Why an image could not be read.
pub(crate) enum ReadFailure {
    TooLarge,
    /// Only the kind of the problem: the path can say something about a person.
    Unreadable(ErrorKind),
}

impl ImageFile {
    /// An image already in memory.
    pub fn bytes(bytes: impl Into<Vec<u8>>) -> Self {
        Self(Source::Bytes(bytes.into()))
    }

    /// An image file on this computer. It is read when the call is sent. Its name is not sent.
    pub fn path(path: impl AsRef<Path>) -> Self {
        Self(Source::Path(path.as_ref().to_owned()))
    }

    /// A stream, such as a `tokio::fs::File` or the body of a download. Reading stops past
    /// 9 MB. The whole stream is read before the call is sent, and the time limit starts only
    /// after that.
    pub fn reader(reader: impl AsyncRead + Send + Unpin + 'static) -> Self {
        Self(Source::Reader(Box::new(reader)))
    }

    /// What `Debug` says about it: never a path or the bytes.
    pub(crate) fn describe(&self) -> String {
        match &self.0 {
            Source::Bytes(bytes) => format!("{} bytes", bytes.len()),
            Source::Path(_) => "path".into(),
            Source::Reader(_) => "reader".into(),
        }
    }

    /// The whole file in memory. O(bytes), and never more than 9 MB and one byte are held,
    /// however long the source is.
    pub(crate) async fn read(self) -> Result<Vec<u8>, ReadFailure> {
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
            .map_err(|_| ReadFailure::Unreadable(ErrorKind::Interrupted))?
            .map_err(|error| ReadFailure::Unreadable(error.kind()))?,
            Source::Reader(mut reader) => {
                let mut bytes = Vec::new();
                let mut chunk = vec![0u8; 64 * 1024];
                while bytes.len() <= MAX_BYTES {
                    let room = chunk.len().min(MAX_BYTES + 1 - bytes.len());
                    let mut buffer = ReadBuf::new(&mut chunk[..room]);
                    poll_fn(|context| Pin::new(&mut reader).poll_read(context, &mut buffer))
                        .await
                        .map_err(|error| ReadFailure::Unreadable(error.kind()))?;
                    if buffer.filled().is_empty() {
                        break;
                    }
                    bytes.extend_from_slice(buffer.filled());
                }
                bytes
            }
        };
        if bytes.len() > MAX_BYTES {
            return Err(ReadFailure::TooLarge);
        }
        Ok(bytes)
    }
}

impl From<Vec<u8>> for ImageFile {
    fn from(bytes: Vec<u8>) -> Self {
        Self::bytes(bytes)
    }
}

impl From<PathBuf> for ImageFile {
    fn from(path: PathBuf) -> Self {
        Self(Source::Path(path))
    }
}

impl From<&Path> for ImageFile {
    fn from(path: &Path) -> Self {
        Self::path(path)
    }
}

impl fmt::Debug for ImageFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ImageFile({})", self.describe())
    }
}

/// One uploaded image: `url` is its address, or `error` says why this one could not be saved
/// (send that one again).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UploadedImage {
    pub url: Option<String>,
    pub error: Option<String>,
}

impl<'de> Deserialize<'de> for UploadedImage {
    /// An entry is the address as a text, or an object with the error.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Entry {
            Address(String),
            Failed { error: String },
        }
        Ok(match Entry::deserialize(deserializer)? {
            Entry::Address(url) => Self {
                url: Some(url),
                error: None,
            },
            Entry::Failed { error } => Self {
                url: None,
                error: Some(error),
            },
        })
    }
}

/// The answer of `upload_images`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct UploadImagesResponse {
    /// One entry per image, in the order you sent them.
    pub urls: Vec<UploadedImage>,
}

#[derive(Debug, PartialEq, Eq)]
enum Kind {
    Accepted,
    Heic,
    Other,
}

/// What the first bytes say the file is, by the server's own rules; its name is never looked
/// at. O(1): `header` is at most 4 KiB.
fn kind_of(header: &[u8]) -> Kind {
    if header.starts_with(b"\xff\xd8\xff")
        || header.starts_with(b"\x89PNG\r\n\x1a\n")
        || header.starts_with(b"GIF87a")
        || header.starts_with(b"GIF89a")
        || (header.starts_with(b"RIFF") && header.get(8..12) == Some(b"WEBP"))
    {
        return Kind::Accepted;
    }
    if header.len() < 16 || &header[4..8] != b"ftyp" {
        return Kind::Other;
    }
    // AVIF and HEIC share one container. It names its brand at 8, and the ones it is
    // compatible with from 16 to the end of the first box.
    let is_avif = |brand: &[u8]| brand == b"avif" || brand == b"avis";
    match &header[8..12] {
        brand if is_avif(brand) => Kind::Accepted,
        b"heic" | b"heix" | b"hevc" | b"hevx" | b"heim" | b"heis" => Kind::Heic,
        b"mif1" | b"msf1" => {
            let size = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
            let end = header.len().min(size.max(16) as usize);
            if header[16..end].chunks(4).any(is_avif) {
                Kind::Accepted
            } else {
                Kind::Heic
            }
        }
        _ => Kind::Other,
    }
}

/// The form of an upload and its `Content-Type`, checked against what the API takes. An error
/// means nothing was sent. The files go without their names. O(bytes).
pub(crate) async fn images_form(files: Vec<ImageFile>) -> Result<(Vec<u8>, String), WaysdropError> {
    if files.is_empty() || files.len() > MAX_IMAGES {
        return Err(WaysdropError::InvalidInput(
            "files must be a list of 1 to 7 images. Nothing was sent.".into(),
        ));
    }
    // Random, so no file can end a part early.
    let boundary = format!("waysdrop-{:032x}", rand::random::<u128>());
    let mut body = Vec::new();
    for (index, file) in files.into_iter().enumerate() {
        let refused = |why: &str| {
            WaysdropError::InvalidInput(format!("Image {} {why} Nothing was sent.", index + 1))
        };
        let bytes = file.read().await.map_err(|failure| match failure {
            ReadFailure::TooLarge => refused("is over 9 MB. Make it smaller."),
            ReadFailure::Unreadable(kind) => refused(&format!("could not be read ({kind:?}).")),
        })?;
        match kind_of(&bytes[..bytes.len().min(HEADER_BYTES)]) {
            Kind::Accepted => {}
            Kind::Heic => {
                return Err(refused(
                    "is a HEIC photo (the iPhone format). Turn it into a JPG or PNG.",
                ))
            }
            Kind::Other => return Err(refused("is not a JPG, PNG, WebP, GIF or AVIF image.")),
        }
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"image\"\r\n\
                 Content-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(&bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    Ok((body, format!("multipart/form-data; boundary={boundary}")))
}
