use anyhow::{Context, Result};
use bip39::Mnemonic;
use bitcoin::{
    Address, CompressedPublicKey, Network,
    bip32::{DerivationPath, Xpriv},
    secp256k1::Secp256k1,
};
use rand::{RngCore, rngs::OsRng};
use std::{io::Write, path::Path};
use tempfile::NamedTempFile;
use zeroize::Zeroizing;

fn receive(mnemonic: &Mnemonic, network: Network) -> Result<(DerivationPath, Address)> {
    let coin = if network == Network::Bitcoin { 0 } else { 1 };
    let path: DerivationPath = format!("m/84'/{coin}'/0'/0/0").parse()?;
    let seed = Zeroizing::new(mnemonic.to_seed_normalized(""));
    let root = Xpriv::new_master(network, seed.as_ref())?;
    let secp = Secp256k1::new();
    let key = root.derive_priv(&secp, &path)?.private_key;
    let public = CompressedPublicKey(key.public_key(&secp));
    Ok((path, Address::p2wpkh(&public, network)))
}

pub fn create(network: Network, output: &Path) -> Result<Address> {
    let mut entropy = Zeroizing::new([0u8; 32]);
    OsRng
        .try_fill_bytes(entropy.as_mut())
        .context("OS random number generator unavailable")?;
    let words = Mnemonic::from_entropy(entropy.as_ref())?;
    let (path, address) = receive(&words, network)?;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = NamedTempFile::new_in(parent).context("creating private wallet file")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    writeln!(
        file,
        "network={network}\naddress={address}\npath={path}\npassphrase=\nmnemonic={words}"
    )?;
    file.as_file().sync_all()?;
    file.persist_noclobber(output)
        .map_err(|e| e.error)
        .with_context(|| format!("saving new wallet to {}", output.display()))?;
    #[cfg(unix)]
    std::fs::File::open(parent)?.sync_all()?;
    Ok(address)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_mainnet_address_matches_bip84_vector() {
        let mnemonic = Mnemonic::from_entropy(&[0; 16]).unwrap();
        let (_, address) = receive(&mnemonic, Network::Bitcoin).unwrap();
        assert_eq!(
            address.to_string(),
            "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu"
        );
    }
    #[test]
    fn saved_words_restore_address_and_existing_wallet_is_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("wallet");
        let address = create(Network::Regtest, &file).unwrap();
        assert!(create(Network::Regtest, &file).is_err());
        let contents = Zeroizing::new(std::fs::read_to_string(file).unwrap());
        let words = contents
            .lines()
            .find_map(|s| s.strip_prefix("mnemonic="))
            .unwrap();
        let mnemonic: Mnemonic = words.parse().unwrap();
        assert_eq!(mnemonic.word_count(), 24);
        assert_eq!(receive(&mnemonic, Network::Regtest).unwrap().1, address);
    }
}
