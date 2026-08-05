//! Helpers to locate and open image files together with their `.bmap` sidecar,
//! transparently handling compressed images.
use flate2::read::GzDecoder;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{Read, Result as IoResult};
use std::path::{Path, PathBuf};

use crate::{Discarder, SeekForward};

/// Blanket trait for types that are both [`Read`] and [`SeekForward`].
pub trait ReadSeekForward: Read + SeekForward {}
impl<T: Read + SeekForward> ReadSeekForward for T {}

/// A reader that transparently decompresses gzip encoded images while
/// implementing [`SeekForward`], regardless of whether the underlying
/// image is compressed or not.
pub struct Decoder {
    inner: Box<dyn ReadSeekForward + Send>,
}

impl Decoder {
    /// Wrap an existing reader that already implements [`ReadSeekForward`].
    pub fn new<T: ReadSeekForward + Send + 'static>(inner: T) -> Self {
        Self {
            inner: Box::new(inner),
        }
    }

    /// Open `path` as an image, transparently decompressing it if its
    /// extension indicates a supported compression format (currently `.gz`).
    pub fn open(path: &Path) -> IoResult<Self> {
        let f = File::open(path)?;
        match path.extension().and_then(OsStr::to_str) {
            Some("gz") => {
                let gz = GzDecoder::new(f);
                Ok(Self::new(Discarder::new(gz)))
            }
            _ => Ok(Self::new(f)),
        }
    }
}

impl Read for Decoder {
    fn read(&mut self, data: &mut [u8]) -> IoResult<usize> {
        self.inner.read(data)
    }
}

impl SeekForward for Decoder {
    fn seek_forward(&mut self, forward: u64) -> IoResult<()> {
        self.inner.seek_forward(forward)
    }
}

/// Prepare `file` to receive an image of `size` bytes.
///
/// Regular files are truncated/extended to `size` up front so that the
/// subsequent [`crate::copy`] only has to deal with the sparse ranges it
/// actually writes; block devices and other non-regular files are left
/// untouched since their size cannot (and does not need to) be changed.
pub fn resize_output_file(file: &File, size: u64) -> IoResult<()> {
    if file.metadata()?.is_file() {
        file.set_len(size)?;
    }
    Ok(())
}

fn with_bmap_extension(path: PathBuf) -> PathBuf {
    let mut p = path.into_os_string();
    p.push(".bmap");
    p.into()
}

/// Look for a `.bmap` file alongside `image`, following the same convention
/// as the reference bmap-tools implementation: `foo.img.bmap`, then
/// `foo.bmap` (stripping one extension at a time), and so on.
pub fn find_bmap(image: &Path) -> Option<PathBuf> {
    let mut bmap = image.to_path_buf();
    loop {
        bmap = with_bmap_extension(bmap);
        if bmap.exists() {
            return Some(bmap);
        }

        // Drop the `.bmap` extension we just appended
        bmap.set_extension("");
        bmap.extension()?;
        // Drop the existing original extension part
        bmap.set_extension("");
    }
}
