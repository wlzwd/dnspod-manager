use crate::dns::{Answer, Provider};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Manager};
use zeroize::Zeroizing;

mod directory;
const NAME: &str = "dns.credentials";
#[cfg(not(target_os = "android"))]
const APP_ID: &str = "com.wlzwd.dnshub";
// The previous ID is read only for desktop upgrades.
#[cfg(not(target_os = "android"))]
const PREVIOUS_ID: &str = "com.wlzwd.dnspodmanager";
const FORMAT: u8 = 1;
// Only the original two providers ever used separate files.
const LEGACY_FILES: [(Provider, &str); 2] = [
    (Provider::Dnspod, "dnspod.credentials"),
    (Provider::Aliyun, "alidns.credentials"),
];
const INVALID: &str = "已存凭据无法解密，请在原设备使用或清除后重新连接";
const DAMAGED: &str =
    "dns.credentials 已损坏或版本不兼容。原文件已保留，请先备份并移走该文件再重新连接";
const CHANGED: &str = "凭据文件已被其他程序修改，请重新打开应用后再试";
const WRITE_ERROR: &str = "无法写入凭据文件，请检查可用空间与权限";
const OLD_WARNING: &str =
    "部分旧凭据无法迁移或清理，已保留原文件。请检查原设备、文件内容及读写权限";
const MAX_ENTRY: usize = 16384;
const MAX_FILE: usize = 65536;

// Each entry holds only a base64 representation of the original platform ciphertext.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bundle {
    version: u8,
    last_provider: Option<Provider>,
    accounts: BTreeMap<Provider, String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    ignored_legacy: BTreeSet<Provider>,
}
impl Default for Bundle {
    fn default() -> Self {
        Self {
            version: FORMAT,
            last_provider: None,
            accounts: BTreeMap::new(),
            ignored_legacy: BTreeSet::new(),
        }
    }
}
#[derive(PartialEq, Eq, Default)]
struct Snapshot {
    exists: bool,
    data: Bundle,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    providers: Vec<Provider>,
    last_provider: Option<Provider>,
    warning: Option<String>,
}

pub struct Vault<F> {
    local: PathBuf,
    portable: Option<PathBuf>,
    transform: F,
}

pub fn open(app: &AppHandle) -> Answer<Vault<impl Fn(&[u8], bool) -> Answer<Vec<u8>> + '_>> {
    let local = app
        .path()
        .app_local_data_dir()
        .map_err(|_| "无法获取应用数据目录")?;
    #[cfg(target_os = "android")]
    let portable = None;
    #[cfg(not(target_os = "android"))]
    let portable = std::env::current_exe().ok().and_then(|exe| {
        #[cfg(target_os = "macos")]
        let exe = exe
            .ancestors()
            .find(|p| p.extension().is_some_and(|e| e == "app"))
            .unwrap_or(&exe);
        exe.parent().map(Path::to_path_buf)
    });
    Ok(Vault {
        local,
        portable,
        transform: move |data: &[u8], seal| platform::transform(app, data, seal),
    })
}

fn parse_bundle(bytes: &[u8]) -> Answer<Bundle> {
    let data: Bundle = serde_json::from_slice(bytes).map_err(|_| DAMAGED)?;
    if data.version != FORMAT {
        return Err(DAMAGED.into());
    }
    Ok(data)
}

// Legacy locations are only used during migration. Never follow links when
// deciding that an old file can be removed.
fn read_legacy(path: &Path) -> Answer<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => read_file(path, MAX_FILE),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        _ => Err(OLD_WARNING.into()),
    }
}

struct Legacy {
    path: PathBuf,
    bytes: Vec<u8>,
    data: Bundle,
    combined: bool,
}

fn read_file(path: &Path, limit: usize) -> Answer<Option<Vec<u8>>> {
    let file = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("无法读取凭据文件，请检查权限".into()),
    };
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "无法读取凭据文件")?;
    if bytes.len() > limit {
        return Err("凭据文件过大，已保留原文件".into());
    }
    Ok(Some(bytes))
}

fn remove(path: &Path) -> Answer<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(_) => Err("无法清除凭据文件，请检查权限".into()),
    }
}

impl<F: Fn(&[u8], bool) -> Answer<Vec<u8>>> Vault<F> {
    fn decrypt(&self, provider: Provider, bytes: &[u8]) -> Answer<Zeroizing<String>> {
        if bytes.is_empty() || bytes.len() > MAX_ENTRY {
            return Err(INVALID.into());
        }
        let clear = Zeroizing::new((self.transform)(bytes, false)?);
        let text = std::str::from_utf8(&clear).map_err(|_| INVALID)?;
        // DNSPod's legacy numeric ID and the encrypted provider prefixes bind
        // each ciphertext to its provider even if the JSON keys are swapped.
        let pair = match provider {
            Provider::Dnspod => text,
            Provider::Aliyun => text.strip_prefix("alidns-v1:").ok_or(INVALID)?,
            Provider::Porkbun => text.strip_prefix("porkbun-v1:").ok_or(INVALID)?,
        };
        let (id, secret) = pair.split_once(',').ok_or(INVALID)?;
        provider.validate(id, secret).map_err(|_| INVALID)?;
        Ok(Zeroizing::new(pair.to_owned()))
    }

    fn snapshot(&self) -> Answer<Snapshot> {
        match read_file(&self.local.join(NAME), MAX_FILE)? {
            Some(bytes) => Ok(Snapshot {
                exists: true,
                data: parse_bundle(&bytes)?,
            }),
            None => Ok(Snapshot::default()),
        }
    }

    // The application-data directory is the sole write target. A failed
    // migration leaves the portable source untouched and can be retried.
    fn commit(&self, before: &Snapshot, next: &Bundle) -> Answer<()> {
        if before.data == *next {
            return Ok(());
        }
        let path = self.local.join(NAME);
        if next.accounts.is_empty() && next.ignored_legacy.is_empty() {
            if self.snapshot()? != *before {
                return Err(CHANGED.into());
            }
            if before.exists {
                remove(&path)?
            }
            return Ok(());
        }
        let bytes = serde_json::to_vec(next).map_err(|_| WRITE_ERROR)?;
        if bytes.len() > MAX_FILE {
            return Err(WRITE_ERROR.into());
        }
        fs::create_dir_all(&self.local).map_err(|_| WRITE_ERROR)?;
        let tmp = self
            .local
            .join(format!(".dns.credentials.{}.tmp", std::process::id()));
        let mut options = fs::OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut f = options.open(&tmp).map_err(|_| WRITE_ERROR)?;
        let result = (|| -> Answer<()> {
            f.write_all(&bytes)
                .and_then(|_| f.sync_all())
                .map_err(|_| WRITE_ERROR)?;
            drop(f);
            if self.snapshot()? != *before {
                return Err(CHANGED.into());
            }
            fs::rename(&tmp, &path).map_err(|_| WRITE_ERROR)?;
            #[cfg(unix)]
            fs::File::open(&self.local)
                .and_then(|d| d.sync_all())
                .map_err(|_| WRITE_ERROR)?;
            if self.snapshot()?.data != *next {
                return Err("凭据回读校验失败，未清理旧文件".into());
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result
    }

    fn old_dir(&self) -> Option<&Path> {
        let dir = self.portable.as_deref()?;
        if dir == self.local
            || matches!((fs::canonicalize(dir),fs::canonicalize(&self.local)),(Ok(a),Ok(b)) if a==b)
        {
            return None;
        }
        Some(dir)
    }

    fn legacy_paths(&self) -> Vec<(PathBuf, Option<Provider>)> {
        let mut dirs = Vec::new();
        #[cfg(not(target_os = "android"))]
        if self.local.file_name().is_some_and(|n| n == APP_ID) {
            let previous = self.local.with_file_name(PREVIOUS_ID);
            // Never treat a link back to the new profile as a cleanup target.
            if previous.is_dir()
                && !previous.is_symlink()
                && !matches!((fs::canonicalize(&previous), fs::canonicalize(&self.local)), (Ok(a),Ok(b)) if a == b)
            {
                dirs.push(previous);
            }
        }
        if let Some(dir) = self.old_dir() {
            if !dirs.iter().any(|d| d == dir) {
                dirs.push(dir.to_path_buf());
            }
        }
        let mut paths: Vec<_> = dirs.iter().map(|dir| (dir.join(NAME), None)).collect();
        dirs.push(self.local.clone());
        for dir in dirs {
            for (provider, name) in LEGACY_FILES {
                paths.push((dir.join(name), Some(provider)));
            }
        }
        paths
    }

    fn source(path: PathBuf, single: Option<Provider>) -> Answer<Option<Legacy>> {
        let Some(bytes) = read_legacy(&path)? else {
            return Ok(None);
        };
        let data = if let Some(provider) = single {
            let mut data = Bundle::default();
            data.accounts.insert(provider, STANDARD.encode(&bytes));
            data
        } else {
            parse_bundle(&bytes)?
        };
        Ok(Some(Legacy {
            path,
            bytes,
            data,
            combined: single.is_none(),
        }))
    }

    fn decode(&self, provider: Provider, encoded: &str) -> Answer<Zeroizing<String>> {
        self.decrypt(provider, &STANDARD.decode(encoded).map_err(|_| INVALID)?)
    }

    // Keep an existing local account and its auto-login preference. A source
    // containing even one conflicting or bad entry must be kept in full.
    pub fn start(&self, legacy_last: Option<&str>) -> Answer<Saved> {
        let before = self.snapshot()?;
        let mut next = before.data.clone();
        let mut cleanup = Vec::new();
        let mut warning = None;
        let mut old_preference = None;
        for (path, single) in self.legacy_paths() {
            let source = match Self::source(path, single) {
                Ok(Some(source)) => source,
                Ok(None) => continue,
                Err(_) => {
                    warning = Some(OLD_WARNING.to_string());
                    continue;
                }
            };
            if source.combined && old_preference.is_none() {
                // The previous system profile takes priority over portable copies.
                old_preference = Some(source.data.last_provider);
                if !before.exists {
                    next.ignored_legacy.clone_from(&source.data.ignored_legacy);
                }
            }
            let mut complete = !source.data.accounts.is_empty()
                || (!source.data.ignored_legacy.is_empty()
                    && source.data.ignored_legacy.is_subset(&next.ignored_legacy));
            for (&provider, entry) in &source.data.accounts {
                if next.ignored_legacy.contains(&provider)
                    || next.accounts.get(&provider).is_some_and(|v| v != entry)
                    || self.decode(provider, entry).is_err()
                {
                    complete = false;
                    continue;
                }
                next.accounts.insert(provider, entry.clone());
            }
            if complete {
                cleanup.push(source)
            } else {
                warning = Some(OLD_WARNING.to_string())
            }
        }
        if !before.exists {
            let preferred = old_preference.unwrap_or_else(|| match legacy_last {
                Some("none") => None,
                Some("dnspod") => Some(Provider::Dnspod),
                Some("aliyun") => Some(Provider::Aliyun),
                _ => next.accounts.keys().next().copied(),
            });
            next.last_provider = preferred.filter(|p| next.accounts.contains_key(p));
        }
        if self.commit(&before, &next).is_err() {
            warning =
                Some("无法迁移到应用数据目录，旧文件已保留。请检查写入权限并重新启动".to_string());
            next = before.data;
        } else {
            for source in cleanup {
                // Also covers an interrupted migration where the destination
                // was written on a previous launch but cleanup never finished.
                if !matches!(self.snapshot(),Ok(s) if s.exists && s.data==next)
                    || !matches!(read_legacy(&source.path),Ok(Some(b)) if b==source.bytes)
                    || remove(&source.path).is_err()
                {
                    warning = Some(OLD_WARNING.to_string());
                }
            }
        }
        Ok(Saved {
            providers: next.accounts.keys().copied().collect(),
            last_provider: next.last_provider.filter(|p| next.accounts.contains_key(p)),
            warning,
        })
    }

    #[cfg(test)]
    fn read(&self, provider: Provider) -> Answer<Option<Zeroizing<String>>> {
        Ok(self.bound_secret(provider)?.map(|(secret, _)| secret))
    }

    pub fn bound_secret(&self, provider: Provider) -> Answer<Option<(Zeroizing<String>, String)>> {
        self.snapshot()?
            .data
            .accounts
            .get(&provider)
            .map(|entry| Ok((self.decode(provider, entry)?, directory::stamp(entry))))
            .transpose()
    }

    pub fn save(&self, provider: Provider, token: &str) -> Answer<String> {
        let before = self.snapshot()?;
        let clear = Zeroizing::new(match provider {
            Provider::Dnspod => token.to_owned(),
            Provider::Aliyun => format!("alidns-v1:{token}"),
            Provider::Porkbun => format!("porkbun-v1:{token}"),
        });
        let cipher = (self.transform)(clear.as_bytes(), true)?;
        if self.decrypt(provider, &cipher)?.as_str() != token {
            return Err(INVALID.into());
        }
        let mut next = before.data.clone();
        let encoded = STANDARD.encode(cipher);
        let stamp = directory::stamp(&encoded);
        next.accounts.insert(provider, encoded);
        next.ignored_legacy.remove(&provider);
        next.last_provider = Some(provider);
        self.commit(&before, &next)?;
        Ok(stamp)
    }

    pub fn select(&self, provider: Provider) -> Answer<()> {
        let before = self.snapshot()?;
        if !before.data.accounts.contains_key(&provider) {
            return Ok(());
        }
        let mut next = before.data.clone();
        next.last_provider = Some(provider);
        self.commit(&before, &next)
    }

    pub fn erase(&self, provider: Provider, stop_auto: bool) -> Answer<()> {
        let before = self.snapshot()?;
        let mut next = before.data.clone();
        next.accounts.remove(&provider);
        if stop_auto || next.last_provider == Some(provider) {
            next.last_provider = None
        }
        // A conflicting or read-only source may still exist. Remember the
        // user's choice without ever editing that file or importing it again.
        let leftover = self.legacy_paths().into_iter().any(|(path, single)| {
            if single.is_some_and(|p| p != provider) {
                return false;
            }
            match Self::source(path, single) {
                Ok(Some(source)) => source.data.accounts.contains_key(&provider),
                Ok(None) => false,
                Err(_) => true,
            }
        });
        if leftover {
            next.ignored_legacy.insert(provider);
        } else {
            next.ignored_legacy.remove(&provider);
        }
        self.commit(&before, &next)?;
        // An unavailable cache must never prevent deleting a credential.
        self.discard_domains(provider);
        Ok(())
    }
}

#[cfg(test)]
mod tests;

#[cfg(windows)]
mod platform {
    use super::*;
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    pub fn transform(_: &AppHandle, data: &[u8], seal: bool) -> Answer<Vec<u8>> {
        dpapi(data, seal)
    }
    pub(super) fn dpapi(data: &[u8], seal: bool) -> Answer<Vec<u8>> {
        use std::ptr::{null, null_mut};
        let input = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        };
        let mut out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        };
        // DPAPI allocates the result with LocalAlloc. Copy once, wipe and free it.
        unsafe {
            let ok = if seal {
                CryptProtectData(
                    &input,
                    null(),
                    null(),
                    null(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut out,
                )
            } else {
                CryptUnprotectData(
                    &input,
                    null_mut(),
                    null(),
                    null(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut out,
                )
            };
            if ok == 0 || out.pbData.is_null() {
                return Err(if seal {
                    "Windows 无法保护凭据"
                } else {
                    INVALID
                }
                .into());
            }
            let bytes = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
            let result = bytes.to_vec();
            zeroize::Zeroize::zeroize(bytes);
            LocalFree(out.pbData.cast());
            Ok(result)
        }
    }
    #[test]
    fn round_trip() {
        let clear = b"12345,test-token-only";
        let mut encrypted = dpapi(clear, true).unwrap();
        assert!(!encrypted.windows(clear.len()).any(|b| b == clear));
        assert_eq!(dpapi(&encrypted, false).unwrap(), clear);
        let end = encrypted.len() - 1;
        encrypted[end] ^= 1;
        assert!(dpapi(&encrypted, false).is_err());
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use ring::{
        aead::*,
        rand::{SecureRandom, SystemRandom},
    };
    use security_framework::passwords::{get_generic_password, set_generic_password};
    pub fn transform(_: &AppHandle, data: &[u8], seal: bool) -> Answer<Vec<u8>> {
        let rng = SystemRandom::new();
        let mut import_key = false;
        let material = Zeroizing::new(match get_generic_password(APP_ID, "local-v1") {
            Ok(bytes) => bytes,
            Err(e) if !seal && e.code() == -25300 => {
                import_key = true;
                get_generic_password(PREVIOUS_ID, "local-v1")
                    .map_err(|_| "无法读取旧版钥匙串，请检查授权")?
            }
            Err(e) if seal && e.code() == -25300 => {
                let mut bytes = vec![0; 32];
                rng.fill(&mut bytes).map_err(|_| "无法生成本机密钥")?;
                set_generic_password(APP_ID, "local-v1", &bytes).map_err(|_| "无法写入钥匙串")?;
                bytes
            }
            _ => return Err("无法访问 macOS 钥匙串，请检查授权".into()),
        });
        let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &material).map_err(|_| INVALID)?);
        if seal {
            let mut iv = [0; 12];
            rng.fill(&mut iv).map_err(|_| "无法生成随机数")?;
            let mut buf = data.to_vec();
            key.seal_in_place_append_tag(Nonce::assume_unique_for_key(iv), Aad::empty(), &mut buf)
                .map_err(|_| "加密失败")?;
            let mut out = iv.to_vec();
            out.extend(buf);
            Ok(out)
        } else {
            if data.len() < 28 {
                return Err(INVALID.into());
            }
            let (iv, body) = data.split_at(12);
            let mut buf = Zeroizing::new(body.to_vec());
            let clear = key
                .open_in_place(
                    Nonce::try_assume_unique_for_key(iv).map_err(|_| INVALID)?,
                    Aad::empty(),
                    &mut buf,
                )
                .map_err(|_| INVALID)?;
            // Only adopt a legacy key after authenticating a real ciphertext.
            if import_key {
                set_generic_password(APP_ID, "local-v1", &material)
                    .map_err(|_| "无法迁移钥匙串")?;
            }
            Ok(clear.to_vec())
        }
    }
}
#[cfg(target_os = "android")]
mod platform {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};
    pub fn transform(app: &AppHandle, data: &[u8], seal: bool) -> Answer<Vec<u8>> {
        let handle = app.state::<tauri::plugin::PluginHandle<tauri::Wry>>();
        let encoded: String = handle
            .run_mobile_plugin(
                "transform",
                serde_json::json!({"input":STANDARD.encode(data),"seal":seal}),
            )
            .map_err(|_| {
                if seal {
                    "Android Keystore 无法加密凭据"
                } else {
                    INVALID
                }
            })?;
        STANDARD.decode(encoded).map_err(|_| INVALID.into())
    }
}
