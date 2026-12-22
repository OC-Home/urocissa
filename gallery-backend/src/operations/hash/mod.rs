use anyhow::{Context, Result};
use arrayvec::ArrayString;
use blake3::Hasher;
use rand::{RngExt, distr::Alphanumeric};
use std::{fs::File, io::Read};

pub fn blake3_hasher(
    mut file: File,
    cancel: &tokio_util::sync::CancellationToken,
) -> Result<Option<ArrayString<64>>> {
    let mut hasher = Hasher::new();
    let mut buffer = vec![0u8; 512 * 1024];

    loop {
        if cancel.is_cancelled() {
            return Ok(None);
        }
        let n = file.read(&mut buffer).context("Failed to read file")?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(Some(hasher.finalize().to_hex()))
}

pub fn generate_random_hash() -> ArrayString<64> {
    let hash: String = rand::rng()
        .sample_iter(&Alphanumeric)
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        .take(64)
        .map(char::from)
        .collect();

    ArrayString::<64>::from(&hash).unwrap()
}
