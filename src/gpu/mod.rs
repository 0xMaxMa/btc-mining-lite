use anyhow::{Result, ensure};
use bitcoin::{
    Network,
    blockdata::constants::genesis_block,
    consensus::serialize,
    hashes::{Hash, HashEngine, sha256},
};

#[cfg(target_os = "macos")]
mod metal_backend;
#[cfg(target_os = "macos")]
pub use metal_backend::{Device, inventory};
#[cfg(not(target_os = "macos"))]
mod cuda;
#[cfg(not(target_os = "macos"))]
pub use cuda::{Device, inventory};

const INPUT_WORDS: usize = 21;

// Words shared by all lanes in one dispatch.
pub fn input(header: &[u8; 80], target: &[u8; 32], start: u32, count: u32) -> [u32; INPUT_WORDS] {
    let mut engine = sha256::Hash::engine();
    engine.input(&header[..64]);
    let midstate = engine.midstate().to_byte_array();
    let mut words = [0; INPUT_WORDS];
    for (word, bytes) in words.iter_mut().zip(
        midstate
            .chunks_exact(4)
            .chain(header[64..76].chunks_exact(4))
            .chain(target.chunks_exact(4)),
    ) {
        *word = u32::from_be_bytes(bytes.try_into().unwrap());
    }
    words[19] = start;
    words[20] = count;
    words
}

pub fn open() -> Result<Device> {
    let mut device = Device::new()?;
    // Check both sides of the target boundary on the actual device before mining.
    let genesis = genesis_block(Network::Bitcoin);
    let header = serialize(&genesis.header).try_into().unwrap();
    let mut target = genesis.block_hash().to_byte_array();
    target.reverse();
    let nonce = genesis.header.nonce;
    ensure!(
        device.search(&input(&header, &target, nonce - 1, 3))? == Some(1),
        "GPU failed genesis hash self-test"
    );
    *target.last_mut().unwrap() -= 1;
    ensure!(
        device.search(&input(&header, &target, nonce, 1))?.is_none(),
        "GPU failed target comparison self-test"
    );
    Ok(device)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitcoin::hashes::sha256d;

    #[test]
    #[ignore = "requires a physical Metal or CUDA GPU"]
    fn gpu_matches_cpu_across_nonce_ranges() {
        let mut device = open().unwrap();
        let mut header: [u8; 80] = std::array::from_fn(|i| (i * 23) as u8);
        for (start, count) in [(0u32, 1u32), (1234, 385), (u32::MAX - 4095, 4096)] {
            let hash_at = |header: &mut [u8; 80], nonce: u32| {
                header[76..].copy_from_slice(&nonce.to_le_bytes());
                let mut hash = sha256d::Hash::hash(header).to_byte_array();
                hash.reverse();
                hash
            };
            let target = (0..count)
                .map(|i| hash_at(&mut header, start + i))
                .min()
                .unwrap();
            let expected = (0..count).find(|i| hash_at(&mut header, start + *i) <= target);
            assert_eq!(
                device
                    .search(&input(&header, &target, start, count))
                    .unwrap(),
                expected
            );
            assert_eq!(
                device
                    .search(&input(&header, &[0; 32], start, count))
                    .unwrap(),
                None
            );
        }
    }
}
