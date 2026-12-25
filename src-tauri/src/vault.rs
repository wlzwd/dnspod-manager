use crate::dns::Answer;
use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Manager};
use zeroize::Zeroizing;

const NAME: &str = "dnspod.credentials";
const INVALID: &str = "已存凭据无法解密，请在原设备使用或清除后重新连接";
fn paths(app: &AppHandle) -> Answer<Vec<PathBuf>> {
    let local = app
        .path()
        .app_local_data_dir()
        .map_err(|_| "无法获取应用数据目录")?
        .join(NAME);
    #[cfg(target_os = "android")]
    return Ok(vec![local]);
    #[cfg(not(target_os = "android"))]
    {
        let exe = std::env::current_exe().map_err(|_| "找不到程序所在目录")?;
        let parent = exe.parent().ok_or("程序路径异常")?;
        #[cfg(target_os = "macos")]
        let parent = exe
            .ancestors()
            .find(|p| p.extension().is_some_and(|e| e == "app"))
            .and_then(Path::parent)
            .unwrap_or(parent);
        Ok(vec![parent.join(NAME), local])
    }
}
pub fn read(app: &AppHandle) -> Answer<Option<Zeroizing<String>>> {
    for path in paths(app)? {
        match fs::read(path) {
            Ok(bytes) => {
                if bytes.len() > 16384 {
                    return Err(INVALID.into());
                }
                let clear = platform::transform(app, &bytes, false)?;
                let s = Zeroizing::new(String::from_utf8(clear).map_err(|_| INVALID)?);
                if !s.contains(',') {
                    return Err(INVALID.into());
                }
                return Ok(Some(s));
            }
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(_) => return Err("无法读取凭据文件，请检查权限".into()),
        }
    }
    Ok(None)
}
fn write_file(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut f = options.open(&tmp)?;
    let result = (|| {
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
pub fn save(app: &AppHandle, token: &str) -> Answer<Option<String>> {
    let data = platform::transform(app, token.as_bytes(), true)?;
    let files = paths(app)?;
    for (i, path) in files.iter().enumerate() {
        if write_file(path, &data).is_ok() {
            for other in &files {
                if other != path && other.exists() && fs::remove_file(other).is_err() {
                    return Ok(Some("凭据已保存，但旧位置仍有副本，请检查文件权限".into()));
                }
            }
            return Ok((i > 0).then(|| "程序目录不可写，已改用本机应用数据目录保存".into()));
        }
        if path.exists() {
            return Err("旧凭据文件不可覆盖，请检查写入权限".into());
        }
    }
    Err("无法写入凭据文件，请检查可用空间与权限".into())
}
pub fn erase(app: &AppHandle) -> Answer<()> {
    for path in paths(app)? {
        if let Err(e) = fs::remove_file(&path) {
            if e.kind() != ErrorKind::NotFound {
                return Err("无法清除凭据文件，请检查权限".into());
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
mod platform {
    use super::*;
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    pub fn transform(_: &AppHandle, data: &[u8], seal: bool) -> Answer<Vec<u8>> {
        dpapi(data, seal)
    }
    fn dpapi(data: &[u8], seal: bool) -> Answer<Vec<u8>> {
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
    const SERVICE: &str = "com.wlzwd.dnspodmanager";
    pub fn transform(_: &AppHandle, data: &[u8], seal: bool) -> Answer<Vec<u8>> {
        let rng = SystemRandom::new();
        let material = Zeroizing::new(match get_generic_password(SERVICE, "local-v1") {
            Ok(bytes) => bytes,
            Err(e) if seal && e.code() == -25300 => {
                let mut bytes = vec![0; 32];
                rng.fill(&mut bytes).map_err(|_| "无法生成本机密钥")?;
                set_generic_password(SERVICE, "local-v1", &bytes).map_err(|_| "无法写入钥匙串")?;
                bytes
            }
            _ => return Err("无法访问 macOS 钥匙串，请检查授权".into()),
        });
        let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &material).map_err(|_| INVALID)?);
        drop(material);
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
            Ok(key
                .open_in_place(
                    Nonce::try_assume_unique_for_key(iv).map_err(|_| INVALID)?,
                    Aad::empty(),
                    &mut buf,
                )
                .map_err(|_| INVALID)?
                .to_vec())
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
