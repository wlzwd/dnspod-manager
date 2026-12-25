use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use Provider::{Aliyun as A, Dnspod as D, Porkbun as P};
fn legacy_name(provider: Provider) -> &'static str {
    LEGACY_FILES.iter().find(|(p, _)| *p == provider).unwrap().1
}
const PORK: &str = "pk1_sb_fixture,sk1_sb_dummy";
#[cfg(not(windows))]
const PORK_TAGGED: &str = "porkbun-v1:pk1_sb_fixture,sk1_sb_dummy";

const DNS: &str = "123,test-dns-token";
const UPDATED: &str = "456,another-dns-token";
const ALI: &str = "TestAccount,test-ali-token";
const TAGGED: &str = "alidns-v1:TestAccount,test-ali-token";

#[cfg(windows)]
fn transform(data: &[u8], seal: bool) -> Answer<Vec<u8>> {
    platform::dpapi(data, seal)
}
// Other CI targets use opaque fixtures; no user keychain or device required.
#[cfg(not(windows))]
fn transform(data: &[u8], seal: bool) -> Answer<Vec<u8>> {
    if seal && data.starts_with(b"{") {
        return Ok([b"directory:".as_slice(), data].concat());
    }
    if !seal && data.starts_with(b"directory:") {
        return Ok(data[10..].to_vec());
    }
    for (i, raw) in [DNS, UPDATED, TAGGED, PORK_TAGGED].iter().enumerate() {
        let blob = [0xf0, i as u8, 0xc1];
        if seal && data == raw.as_bytes() {
            return Ok(blob.to_vec());
        }
        if !seal && data == blob {
            return Ok(raw.as_bytes().to_vec());
        }
    }
    Err(INVALID.into())
}

type TestVault = Vault<fn(&[u8], bool) -> Answer<Vec<u8>>>;
struct TestDir(PathBuf);
impl TestDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "dnshub-store-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn vault(&self) -> TestVault {
        Vault {
            local: self.0.clone(),
            portable: None,
            transform,
        }
    }
    fn legacy(&self, p: Provider, clear: &str) -> Vec<u8> {
        let cipher = transform(clear.as_bytes(), true).unwrap();
        fs::write(self.0.join(legacy_name(p)), &cipher).unwrap();
        cipher
    }
    fn block_tmp(&self) -> PathBuf {
        let p = self
            .0
            .join(format!(".dns.credentials.{}.tmp", std::process::id()));
        fs::create_dir(&p).unwrap();
        p
    }
}
impl Drop for TestDir {
    fn drop(&mut self) {
        if self.0.parent() == Some(std::env::temp_dir().as_path())
            && self
                .0
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("dnshub-store-test-")
        {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
}
fn check(v: &TestVault, p: Provider, expected: &str) {
    assert_eq!(v.read(p).unwrap().unwrap().as_str(), expected)
}

fn zone(name: &str) -> crate::dns::Domain {
    crate::dns::Domain {
        id: name.into(),
        name: name.into(),
        ..Default::default()
    }
}
#[test]
fn directory_restart_isolated_by_saved_credential() {
    let dir = TestDir::new();
    let v = dir.vault();
    let dn = v.save(D, DNS).unwrap();
    let ali = v.save(A, ALI).unwrap();
    let pork = v.save(P, PORK).unwrap();
    let mut locked = zone("example.com");
    locked.external = true;
    locked.blocked = true;
    let original = fs::read(dir.0.join(NAME)).unwrap();
    v.remember_domains(A, &ali, &[zone("example.com")]).unwrap();
    v.remember_domains(D, &dn, &[zone("dns.test")]).unwrap();
    v.remember_domains(P, &pork, &[locked.clone()]).unwrap();
    let cache = dir.vault().cached_domains().unwrap();
    assert_eq!(cache.len(), 3);
    assert!(!cache[&A][0].blocked);
    assert_eq!(cache[&P][0], locked);
    assert_eq!(fs::read(dir.0.join(NAME)).unwrap(), original);
    assert_eq!(v.start(None).unwrap().last_provider, Some(P));
    #[cfg(windows)]
    assert!(
        !String::from_utf8_lossy(&fs::read(dir.0.join("dns.domains")).unwrap())
            .contains("example.com")
    );
    let updated = v.save(D, UPDATED).unwrap();
    assert_ne!(dn, updated);
    assert!(v.check_stamp(D, &dn).is_err());
    assert!(v
        .remember_domains(D, &dn, &[zone("obsolete.test")])
        .is_err());
    assert!(!v.cached_domains().unwrap().contains_key(&D));
    v.remember_domains(D, &updated, &[zone("new.test")])
        .unwrap();
    v.erase(P, false).unwrap();
    let cache = v.cached_domains().unwrap();
    assert_eq!(cache.len(), 2);
    assert_eq!(cache[&D][0].name, "new.test");
    assert_eq!(cache[&A][0].name, "example.com");
    v.erase(A, false).unwrap();
    v.erase(D, true).unwrap();
    assert!(!dir.0.join("dns.domains").exists());
    assert!(v.cached_domains().unwrap().is_empty());
}

#[test]
fn broken_directory_can_be_rebuilt_without_touching_credentials() {
    let dir = TestDir::new();
    let v = dir.vault();
    let tag = v.save(A, ALI).unwrap();
    let original = fs::read(dir.0.join(NAME)).unwrap();
    fs::write(dir.0.join("dns.domains"), b"broken").unwrap();
    assert!(v.cached_domains().unwrap().is_empty());
    let tmp = dir
        .0
        .join(format!(".dns.domains.{}.tmp", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    assert!(v.remember_domains(A, &tag, &[zone("one.test")]).is_err());
    check(&v, A, ALI);
    fs::remove_dir(&tmp).unwrap();
    v.remember_domains(A, &tag, &[zone("one.test")]).unwrap();
    assert_eq!(v.cached_domains().unwrap()[&A].len(), 1);
    v.remember_domains(A, &tag, &[]).unwrap();
    assert!(v.cached_domains().unwrap()[&A].is_empty());
    assert_eq!(fs::read(dir.0.join(NAME)).unwrap(), original);
}

#[cfg(not(target_os = "android"))]
#[test]
fn migrate_previous_application_id() {
    let dir = TestDir::new();
    let old = TestVault {
        local: dir.0.join(PREVIOUS_ID),
        ..dir.vault()
    };
    let hub = TestVault {
        local: dir.0.join(APP_ID),
        ..dir.vault()
    };
    old.save(D, DNS).unwrap();
    old.save(P, PORK).unwrap();
    old.save(A, ALI).unwrap();
    let saved = hub.start(None).unwrap();
    assert_eq!(saved.providers, vec![D, A, P]);
    assert_eq!(saved.last_provider, Some(A));
    assert!(saved.warning.is_none());
    assert!(!old.local.join(NAME).exists());
    check(&hub, D, DNS);
    check(&hub, A, ALI);
    check(&hub, P, PORK);
    old.save(D, UPDATED).unwrap();
    assert!(hub.start(None).unwrap().warning.is_some());
    check(&old, D, UPDATED);
    check(&hub, D, DNS);
    hub.erase(D, false).unwrap();
    assert_eq!(hub.start(None).unwrap().providers, vec![A, P]);
}

#[cfg(not(target_os = "android"))]
#[test]
fn preserve_opt_out_when_importing_old_profile() {
    let dir = TestDir::new();
    let old = TestVault {
        local: dir.0.join(PREVIOUS_ID),
        portable: Some(dir.0.clone()),
        transform,
    };
    old.save(D, DNS).unwrap();
    dir.legacy(D, UPDATED);
    old.erase(D, true).unwrap();
    let hub = TestVault {
        local: dir.0.join(APP_ID),
        portable: Some(dir.0.clone()),
        transform,
    };
    assert!(hub.start(None).unwrap().providers.is_empty());
    assert!(!old.local.join(NAME).exists());
    assert!(hub.snapshot().unwrap().data.ignored_legacy.contains(&D));
    assert!(hub.start(None).unwrap().providers.is_empty());
}

#[test]
fn v21_upgrade_and_three_provider_isolation() {
    let dir = TestDir::new();
    let v = dir.vault();
    v.save(D, DNS).unwrap();
    v.save(A, ALI).unwrap();
    let original = v.snapshot().unwrap().data;
    v.save(P, PORK).unwrap();
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    let saved = v.start(None).unwrap();
    assert_eq!(saved.providers, vec![D, A, P]);
    assert_eq!(saved.last_provider, Some(P));
    check(&v, P, PORK);
    let data = v.snapshot().unwrap().data;
    assert!(v.decode(A, &data.accounts[&P]).is_err());
    assert!(v.decode(P, &data.accounts[&D]).is_err());
    assert!(!fs::read_to_string(dir.0.join(NAME))
        .unwrap()
        .contains("sk1_sb_dummy"));
    v.erase(P, true).unwrap();
    let after = v.start(None).unwrap();
    assert_eq!(after.providers, vec![D, A]);
    assert_eq!(v.snapshot().unwrap().data.accounts, original.accounts);
    check(&v, D, DNS);
    check(&v, A, ALI);
}
#[test]
fn single_file_upsert_select_and_forget() {
    let dir = TestDir::new();
    let v = dir.vault();
    assert!(v.start(None).unwrap().providers.is_empty());
    assert!(!dir.0.join(NAME).exists());
    v.save(D, DNS).unwrap();
    v.save(A, ALI).unwrap();
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    let text = fs::read_to_string(dir.0.join(NAME)).unwrap();
    for secret in ["test-dns-token", "test-ali-token", "TestAccount"] {
        assert!(!text.contains(secret))
    }
    let info = v.start(Some("dnspod")).unwrap();
    assert_eq!(info.providers, vec![D, A]);
    assert_eq!(info.last_provider, Some(A));
    let other = v.snapshot().unwrap().data.accounts[&A].clone();
    v.save(D, UPDATED).unwrap();
    check(&v, D, UPDATED);
    check(&v, A, ALI);
    assert_eq!(v.snapshot().unwrap().data.accounts[&A], other);
    v.select(A).unwrap();
    v.erase(D, false).unwrap();
    assert_eq!(v.start(None).unwrap().last_provider, Some(A));
    assert!(v.read(D).unwrap().is_none());
    check(&v, A, ALI);
    v.erase(A, true).unwrap();
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
}
#[test]
fn migrate_both_directories_and_retry_interrupted_cleanup() {
    let dir = TestDir::new();
    let other = TestDir::new();
    let mut v = dir.vault();
    v.portable = Some(other.0.clone());
    let old = dir.legacy(D, DNS);
    other.legacy(A, TAGGED);
    let info = v.start(Some("aliyun")).unwrap();
    assert!(info.warning.is_none());
    assert_eq!(info.last_provider, Some(A));
    assert!(dir.0.join(NAME).is_file());
    assert!(!dir.0.join(legacy_name(D)).exists());
    assert!(!other.0.join(legacy_name(A)).exists());
    let data = fs::read(dir.0.join(NAME)).unwrap();
    assert_eq!(
        v.snapshot().unwrap().data.accounts[&D],
        STANDARD.encode(&old)
    );
    fs::write(dir.0.join(legacy_name(D)), old).unwrap();
    assert!(v.start(None).unwrap().warning.is_none());
    assert!(!dir.0.join(legacy_name(D)).exists());
    assert_eq!(fs::read(dir.0.join(NAME)).unwrap(), data);
    check(&v, D, DNS);
    check(&v, A, ALI);
}
#[test]
fn handles_old_dnspod_install_and_manual_mode() {
    let dir = TestDir::new();
    let v = dir.vault();
    dir.legacy(D, DNS);
    assert_eq!(v.start(None).unwrap().last_provider, Some(D));
    v.save(A, ALI).unwrap();
    v.erase(A, true).unwrap();
    let info = v.start(None).unwrap();
    assert_eq!(info.providers, vec![D]);
    assert_eq!(info.last_provider, None);
    check(&v, D, DNS);
    v.select(D).unwrap();
    v.erase(A, true).unwrap();
    assert_eq!(v.start(None).unwrap().last_provider, None);
}
#[test]
fn migration_preserves_explicit_disable_auto_connect() {
    let dir = TestDir::new();
    dir.legacy(A, TAGGED);
    let v = dir.vault();
    assert_eq!(v.start(Some("none")).unwrap().last_provider, None);
    assert_eq!(v.start(None).unwrap().last_provider, None);
    check(&v, A, ALI)
}
#[test]
fn corrupt_legacy_does_not_discard_valid_credentials() {
    let dir = TestDir::new();
    let v = dir.vault();
    dir.legacy(D, DNS);
    let bad = dir.0.join(legacy_name(A));
    fs::write(&bad, b"broken").unwrap();
    let info = v.start(Some("dnspod")).unwrap();
    assert!(info.warning.is_some());
    assert_eq!(fs::read(&bad).unwrap(), b"broken");
    check(&v, D, DNS);
    assert!(v.read(A).unwrap().is_none());
    v.erase(A, false).unwrap();
    assert!(bad.exists());
    check(&v, D, DNS);
}
#[test]
fn failed_write_retains_original_and_previous_snapshot() {
    let dir = TestDir::new();
    let v = dir.vault();
    let block = dir.block_tmp();
    let old = dir.legacy(D, DNS);
    let info = v.start(None).unwrap();
    assert!(info.warning.is_some());
    assert_eq!(fs::read(dir.0.join(legacy_name(D))).unwrap(), old);
    assert!(info.providers.is_empty());
    assert!(v.read(D).unwrap().is_none());
    fs::remove_dir(block).unwrap();
    assert!(v.start(None).unwrap().warning.is_none());
    dir.block_tmp();
    assert!(v.save(A, ALI).is_err());
    check(&v, D, DNS);
}
#[test]
fn never_writes_to_portable_directory() {
    let dir = TestDir::new();
    let local = TestDir::new();
    let mut v = local.vault();
    v.portable = Some(dir.0.clone());
    let block = local.block_tmp();
    assert!(v.save(D, DNS).is_err());
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
    fs::remove_dir(block).unwrap();
    v.save(D, DNS).unwrap();
    v.save(A, ALI).unwrap();
    assert!(!dir.0.join(NAME).exists());
    assert!(local.0.join(NAME).exists());
    check(&v, D, DNS);
    check(&v, A, ALI);
    v.portable = Some(local.0.clone());
    assert!(v.start(None).unwrap().warning.is_none());
    check(&v, A, ALI);
}
#[test]
fn invalid_or_unknown_container_is_not_overwritten() {
    let dir = TestDir::new();
    let v = dir.vault();
    let path = dir.0.join(NAME);
    for bad in [
        "bad json",
        r#"{"version":2,"accounts":{}}"#,
        r#"{"version":1,"accounts":{"unknown":"abc"}}"#,
    ] {
        fs::write(&path, bad).unwrap();
        assert!(v.start(None).is_err());
        assert!(v.save(D, DNS).is_err());
        assert!(v.erase(A, true).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), bad);
    }
}
#[test]
fn wrong_provider_and_bad_entry_are_isolated() {
    let dir = TestDir::new();
    let v = dir.vault();
    v.save(A, ALI).unwrap();
    let before = v.snapshot().unwrap();
    let mut wrong = before.data.clone();
    wrong.accounts.insert(D, wrong.accounts[&A].clone());
    v.commit(&before, &wrong).unwrap();
    assert!(v.read(D).is_err());
    check(&v, A, ALI);
    v.save(D, DNS).unwrap();
    let before = v.snapshot().unwrap();
    let mut bad = before.data.clone();
    bad.accounts.insert(A, "!!".into());
    v.commit(&before, &bad).unwrap();
    assert!(v.read(A).is_err());
    check(&v, D, DNS);
    v.erase(A, true).unwrap();
    check(&v, D, DNS);
}
#[test]
fn stale_write_and_conflicting_old_copy_cannot_replace_new_account() {
    let dir = TestDir::new();
    let v = dir.vault();
    v.save(D, UPDATED).unwrap();
    let stale = v.snapshot().unwrap();
    dir.legacy(D, DNS);
    assert!(v.start(None).unwrap().warning.is_some());
    assert!(dir.0.join(legacy_name(D)).exists());
    check(&v, D, UPDATED);
    v.save(A, ALI).unwrap();
    let mut next = stale.data.clone();
    next.last_provider = None;
    assert!(v.commit(&stale, &next).is_err());
    check(&v, A, ALI);
    v.erase(D, false).unwrap();
    assert!(dir.0.join(legacy_name(D)).exists());
    assert_eq!(v.start(None).unwrap().providers, vec![A]);
}

fn desktop(local: &TestDir, old: &TestDir) -> TestVault {
    let mut v = local.vault();
    v.portable = Some(old.0.clone());
    v
}
#[test]
fn desktop_moves_combined_once_and_reuses_it_after_exe_moves() {
    let local = TestDir::new();
    let portable = TestDir::new();
    let old = portable.vault();
    old.save(D, DNS).unwrap();
    old.save(A, ALI).unwrap();
    let original = fs::read(portable.0.join(NAME)).unwrap();
    let v = desktop(&local, &portable);
    let saved = v.start(Some("dnspod")).unwrap();
    assert_eq!(saved.providers, vec![D, A]);
    assert_eq!(saved.last_provider, Some(A));
    assert!(saved.warning.is_none());
    assert!(!portable.0.join(NAME).exists());
    assert_eq!(fs::read(local.0.join(NAME)).unwrap(), original);
    check(&v, A, ALI);
    check(&v, D, DNS);
    let elsewhere = TestDir::new();
    let v = desktop(&local, &elsewhere);
    assert_eq!(v.start(None).unwrap().last_provider, Some(A));
    v.save(D, UPDATED).unwrap();
    assert_eq!(fs::read_dir(&elsewhere.0).unwrap().count(), 0);
    check(&v, D, UPDATED);
}
#[test]
fn combined_keeps_manual_mode_and_merges_legacy_account() {
    let local = TestDir::new();
    let portable = TestDir::new();
    let old = portable.vault();
    old.save(D, DNS).unwrap();
    old.erase(A, true).unwrap();
    portable.legacy(A, TAGGED);
    let v = desktop(&local, &portable);
    let saved = v.start(Some("aliyun")).unwrap();
    assert_eq!(saved.providers, vec![D, A]);
    assert_eq!(saved.last_provider, None);
    assert!(saved.warning.is_none());
    assert_eq!(fs::read_dir(&portable.0).unwrap().count(), 0);
    check(&v, D, DNS);
    check(&v, A, ALI);
}
#[test]
fn combined_write_failure_keeps_source_and_retries_safely() {
    let local = TestDir::new();
    let portable = TestDir::new();
    let old = portable.vault();
    old.save(D, DNS).unwrap();
    let bytes = fs::read(portable.0.join(NAME)).unwrap();
    let block = local.block_tmp();
    let v = desktop(&local, &portable);
    let saved = v.start(None).unwrap();
    assert!(saved.warning.is_some());
    assert!(saved.providers.is_empty());
    assert_eq!(fs::read(portable.0.join(NAME)).unwrap(), bytes);
    fs::remove_dir(block).unwrap();
    assert!(v.start(None).unwrap().warning.is_none());
    assert!(!portable.0.join(NAME).exists());
    // Simulate power loss between the verified write and the cleanup.
    fs::write(portable.0.join(NAME), &bytes).unwrap();
    assert!(v.start(None).unwrap().warning.is_none());
    assert!(!portable.0.join(NAME).exists());
    check(&v, D, DNS);
}
#[test]
fn local_account_wins_conflict_and_forgotten_account_stays_forgotten() {
    let local = TestDir::new();
    let portable = TestDir::new();
    let old = portable.vault();
    old.save(D, DNS).unwrap();
    old.save(A, ALI).unwrap();
    let bytes = fs::read(portable.0.join(NAME)).unwrap();
    let v = desktop(&local, &portable);
    v.save(D, UPDATED).unwrap();
    let saved = v.start(None).unwrap();
    assert!(saved.warning.is_some());
    assert_eq!(saved.last_provider, Some(D));
    assert_eq!(fs::read(portable.0.join(NAME)).unwrap(), bytes);
    check(&v, D, UPDATED);
    check(&v, A, ALI);
    v.erase(A, false).unwrap();
    let saved = v.start(None).unwrap();
    assert_eq!(saved.providers, vec![D]);
    assert!(v.read(A).unwrap().is_none());
    check(&v, D, UPDATED);
    v.erase(D, true).unwrap();
    assert!(v.start(None).unwrap().providers.is_empty());
    assert_eq!(fs::read(portable.0.join(NAME)).unwrap(), bytes);
}
#[test]
fn partial_or_damaged_portable_never_replaces_local_data() {
    let local = TestDir::new();
    let portable = TestDir::new();
    let old = portable.vault();
    old.save(D, DNS).unwrap();
    let mut data = old.snapshot().unwrap().data;
    data.accounts.insert(A, "invalid".into());
    let bytes = serde_json::to_vec(&data).unwrap();
    fs::write(portable.0.join(NAME), &bytes).unwrap();
    let v = desktop(&local, &portable);
    assert!(v.start(None).unwrap().warning.is_some());
    assert_eq!(fs::read(portable.0.join(NAME)).unwrap(), bytes);
    check(&v, D, DNS);
    assert!(v.read(A).unwrap().is_none());
    fs::write(portable.0.join(NAME), b"truncated").unwrap();
    let saved = v.start(None).unwrap();
    assert!(saved.warning.is_some());
    assert_eq!(saved.providers, vec![D]);
    check(&v, D, DNS);
    assert_eq!(fs::read(portable.0.join(NAME)).unwrap(), b"truncated");
}
#[test]
fn damaged_destination_preserves_both_sources() {
    let local = TestDir::new();
    let portable = TestDir::new();
    portable.vault().save(A, ALI).unwrap();
    let old = fs::read(portable.0.join(NAME)).unwrap();
    let split = portable.legacy(D, DNS);
    fs::write(local.0.join(NAME), b"truncated").unwrap();
    assert!(desktop(&local, &portable).start(None).is_err());
    assert_eq!(fs::read(local.0.join(NAME)).unwrap(), b"truncated");
    assert_eq!(fs::read(portable.0.join(NAME)).unwrap(), old);
    assert_eq!(fs::read(portable.0.join(legacy_name(D))).unwrap(), split);
}
