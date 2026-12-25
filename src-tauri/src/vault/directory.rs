//! A disposable directory of domain metadata, independent of the credential file.
//! Cache hits are never used for authorization or as a source of records.
use super::*;
use crate::dns::Domain;
use ring::digest::{digest, SHA256};

const CACHE: &str = "dns.domains";
const LIMIT: usize = 16 * 1024 * 1024;
const ERROR: &str = "域名缓存写入失败，下次启动时需重新刷新";

#[derive(Serialize, Deserialize, PartialEq, Eq)]
struct Entry {
    stamp: String,
    domains: Vec<Domain>,
}
type Directory = BTreeMap<Provider, Entry>;

// A replacement key has a different ciphertext even for the same provider.
pub(super) fn stamp(ciphertext: &str) -> String {
    hex::encode(digest(&SHA256, ciphertext.as_bytes()))
}

impl<F: Fn(&[u8], bool) -> Answer<Vec<u8>>> Vault<F> {
    fn read_directory(&self) -> Directory {
        let path = self.local.join(CACHE);
        read_file(&path, LIMIT)
            .ok()
            .flatten()
            .and_then(|bytes| (self.transform)(&bytes, false).ok())
            .and_then(|plain| serde_json::from_slice(&plain).ok())
            .unwrap_or_default()
    }

    fn matching_directory(&self, accounts: &BTreeMap<Provider, String>) -> Directory {
        let mut dir = self.read_directory();
        dir.retain(|p, entry| accounts.get(p).is_some_and(|v| stamp(v) == entry.stamp));
        dir
    }

    pub fn cached_domains(&self) -> Answer<BTreeMap<Provider, Vec<Domain>>> {
        let accounts = self.snapshot()?.data.accounts;
        if accounts.is_empty() {
            return Ok(BTreeMap::new());
        }
        Ok(self
            .matching_directory(&accounts)
            .into_iter()
            .map(|(p, e)| (p, e.domains))
            .collect())
    }

    pub fn check_stamp(&self, provider: Provider, expected: &str) -> Answer<()> {
        if !self
            .snapshot()?
            .data
            .accounts
            .get(&provider)
            .is_some_and(|v| stamp(v) == expected)
        {
            return Err("保存的账号已改变，请刷新域名后重试".into());
        }
        Ok(())
    }

    pub fn remember_domains(
        &self,
        provider: Provider,
        expected: &str,
        domains: &[Domain],
    ) -> Answer<()> {
        let accounts = self.snapshot()?.data.accounts;
        if !accounts
            .get(&provider)
            .is_some_and(|v| stamp(v) == expected)
        {
            return Err("保存的账号已改变，已跳过缓存更新".into());
        }
        let mut dir = self.matching_directory(&accounts);
        if dir
            .get(&provider)
            .is_some_and(|entry| entry.domains == domains)
        {
            return Ok(());
        }
        dir.insert(
            provider,
            Entry {
                stamp: expected.into(),
                domains: domains.to_vec(),
            },
        );
        self.store_directory(&dir)
    }

    pub(super) fn discard_domains(&self, provider: Provider) {
        let mut dir = self.read_directory();
        if dir.remove(&provider).is_some() && self.store_directory(&dir).is_err() {
            // The directory is expendable. Never leave forgotten metadata intentionally.
            let _ = remove(&self.local.join(CACHE));
        }
    }

    fn store_directory(&self, dir: &Directory) -> Answer<()> {
        let path = self.local.join(CACHE);
        if dir.is_empty() {
            return remove(&path);
        }
        let plain = serde_json::to_vec(dir).map_err(|_| ERROR)?;
        if plain.len() > LIMIT {
            return Err(ERROR.into());
        }
        let bytes = (self.transform)(&plain, true).map_err(|_| ERROR)?;
        if bytes.len() > LIMIT {
            return Err(ERROR.into());
        }
        let tmp = self
            .local
            .join(format!(".dns.domains.{}.tmp", std::process::id()));
        let mut opts = fs::OpenOptions::new();
        opts.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp).map_err(|_| ERROR)?;
        let result = f.write_all(&bytes).and_then(|_| f.sync_all());
        drop(f);
        if result.and_then(|_| fs::rename(&tmp, &path)).is_err() {
            let _ = fs::remove_file(&tmp);
            return Err(ERROR.into());
        }
        Ok(())
    }
}
