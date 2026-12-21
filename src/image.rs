//! Disk image inspection and transparent decompression
//! (the DD-image path of the original `iso.c` / `vhd.c` / bled decompressors).

use std::fs::File;
use std::io::{self, Read};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    None,
    Gzip,
    Bzip2,
    Xz,
    Zstd,
}

impl Compression {
    pub fn name(self) -> &'static str {
        match self {
            Compression::None => "none",
            Compression::Gzip => "gzip",
            Compression::Bzip2 => "bzip2",
            Compression::Xz => "xz",
            Compression::Zstd => "zstd",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ImageInfo {
    pub file_size: u64,
    pub compression: Compression,
    /// ISO 9660 volume label, if the image is an ISO.
    pub label: Option<String>,
    pub is_iso: bool,
    /// Sector 0 carries a 0x55AA boot signature (isohybrid / raw disk image).
    pub mbr_signature: bool,
}

impl ImageInfo {
    /// A plain ISO without a hybrid MBR cannot be booted when written verbatim.
    pub fn dd_warning(&self) -> Option<&'static str> {
        if self.is_iso && !self.mbr_signature {
            Some("This ISO is not a hybrid image; a byte-for-byte write may not boot.")
        } else {
            None
        }
    }
}

pub fn detect_compression(head: &[u8]) -> Compression {
    if head.starts_with(&[0x1f, 0x8b]) {
        Compression::Gzip
    } else if head.starts_with(b"BZh") {
        Compression::Bzip2
    } else if head.starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0x00]) {
        Compression::Xz
    } else if head.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        Compression::Zstd
    } else {
        Compression::None
    }
}

/// Parse the first bytes of an uncompressed image.
/// `head` must contain at least the first 0x8800 bytes for ISO detection.
pub fn parse_header(head: &[u8]) -> (bool, Option<String>, bool) {
    let mbr = head.len() >= 512 && head[510] == 0x55 && head[511] == 0xAA;
    let (is_iso, label) = if head.len() >= 0x8000 + 72 && &head[0x8000..0x8006] == b"\x01CD001" {
        let raw = &head[0x8000 + 40..0x8000 + 72];
        let s = String::from_utf8_lossy(raw).trim().to_string();
        (true, if s.is_empty() { None } else { Some(s) })
    } else {
        (false, None)
    };
    (is_iso, label, mbr)
}

fn read_up_to(r: &mut dyn Read, n: usize) -> io::Result<Vec<u8>> {
    let mut buf = vec![0u8; n];
    let mut got = 0;
    while got < n {
        let k = r.read(&mut buf[got..])?;
        if k == 0 {
            break;
        }
        got += k;
    }
    buf.truncate(got);
    Ok(buf)
}

pub fn inspect(path: &str) -> io::Result<ImageInfo> {
    let mut f = File::open(path)?;
    let file_size = f.metadata()?.len();
    let magic = read_up_to(&mut f, 8)?;
    let compression = detect_compression(&magic);
    let (r, _) = open_reader(path)?;
    let mut r = r;
    let head = read_up_to(&mut r, 0x8800)?;
    let (is_iso, label, mbr_signature) = parse_header(&head);
    Ok(ImageInfo { file_size, compression, label, is_iso, mbr_signature })
}

struct Counting<R> {
    inner: R,
    n: Arc<AtomicU64>,
}

impl<R: Read> Read for Counting<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let k = self.inner.read(buf)?;
        self.n.fetch_add(k as u64, Ordering::Relaxed);
        Ok(k)
    }
}

/// Open an image for sequential reading, decompressing on the fly.
/// The returned counter tracks *compressed* bytes consumed from the file, which
/// is what progress should be measured against (`file_size`).
pub fn open_reader(path: &str) -> io::Result<(Box<dyn Read + Send>, Arc<AtomicU64>)> {
    let mut f = File::open(path)?;
    let magic = read_up_to(&mut f, 8)?;
    let comp = detect_compression(&magic);
    let f = File::open(path)?;
    let n = Arc::new(AtomicU64::new(0));
    let c = Counting { inner: io::BufReader::with_capacity(1 << 20, f), n: n.clone() };
    let r: Box<dyn Read + Send> = match comp {
        Compression::None => Box::new(c),
        Compression::Gzip => Box::new(flate2::read::MultiGzDecoder::new(c)),
        Compression::Bzip2 => Box::new(bzip2::read::MultiBzDecoder::new(c)),
        Compression::Xz => Box::new(xz2::read::XzDecoder::new_multi_decoder(c)),
        Compression::Zstd => Box::new(zstd::stream::read::Decoder::new(c)?),
    };
    Ok((r, n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn iso_header_detected() {
        let mut h = vec![0u8; 0x8800];
        h[0x8000..0x8006].copy_from_slice(b"\x01CD001");
        h[0x8028..0x8028 + 8].copy_from_slice(b"MYDISC  ");
        for b in &mut h[0x8028 + 8..0x8048] {
            *b = b' ';
        }
        h[510] = 0x55;
        h[511] = 0xAA;
        let (iso, label, mbr) = parse_header(&h);
        assert!(iso && mbr);
        assert_eq!(label.as_deref(), Some("MYDISC"));
    }

    #[test]
    fn gzip_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.img.gz");
        let mut e = flate2::write::GzEncoder::new(File::create(&p).unwrap(), flate2::Compression::fast());
        e.write_all(&vec![7u8; 100_000]).unwrap();
        e.finish().unwrap();
        let info = inspect(p.to_str().unwrap()).unwrap();
        assert_eq!(info.compression, Compression::Gzip);
        let (mut r, _) = open_reader(p.to_str().unwrap()).unwrap();
        let mut v = Vec::new();
        r.read_to_end(&mut v).unwrap();
        assert_eq!(v.len(), 100_000);
    }
}
