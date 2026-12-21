//! MD5 / SHA-1 / SHA-256 / SHA-512 of an image (port of the checksum feature of `hash.c`;
//! the algorithms themselves come from the RustCrypto crates).

use md5::Md5;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};
use std::fs::File;
use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Hashes {
    pub md5: String,
    pub sha1: String,
    pub sha256: String,
    pub sha512: String,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Hash `r` to the end. `progress(bytes_so_far)` is called periodically;
/// returns `Interrupted` if `cancel` is set.
pub fn hash_reader(
    mut r: impl Read,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> io::Result<Hashes> {
    let (mut m, mut s1, mut s256, mut s512) = (Md5::new(), Sha1::new(), Sha256::new(), Sha512::new());
    let mut buf = vec![0u8; 1 << 20];
    let mut total = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        m.update(&buf[..n]);
        s1.update(&buf[..n]);
        s256.update(&buf[..n]);
        s512.update(&buf[..n]);
        total += n as u64;
        progress(total);
    }
    Ok(Hashes {
        md5: hex(&m.finalize()),
        sha1: hex(&s1.finalize()),
        sha256: hex(&s256.finalize()),
        sha512: hex(&s512.finalize()),
    })
}

pub fn hash_file(path: &str, cancel: &AtomicBool, progress: impl FnMut(u64)) -> io::Result<Hashes> {
    hash_reader(File::open(path)?, cancel, progress)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_vectors_for_abc() {
        let h = hash_reader(&b"abc"[..], &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(h.md5, "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(h.sha1, "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(h.sha256, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert!(h.sha512.starts_with("ddaf35a193617aba"));
    }

    #[test]
    fn cancel_is_honoured() {
        let c = AtomicBool::new(true);
        assert!(hash_reader(&b"abc"[..], &c, |_| {}).is_err());
    }
}
