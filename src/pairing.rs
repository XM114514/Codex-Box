//! One replaceable trust record per user. DPAPI protects both the TLS key and reconnect token.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    net::Ipv4Addr,
    path::PathBuf,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};

#[derive(Serialize, Deserialize, Clone)]
pub struct Pair {
    pub host: Ipv4Addr,
    pub phone: Ipv4Addr,
    pub cert: Vec<u8>,
    pub key: Vec<u8>,
    pub token: String,
    pub control: bool,
    #[serde(default)]
    pub clipboard: bool,
    #[serde(default)]
    pub reading: bool,
    #[serde(default)]
    pub agent: bool,
}
pub(crate) fn protect(bytes: &[u8], seal: bool) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into()?,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let ok = if seal {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        ensure!(ok != 0, "Windows 无法访问本机配对记录");
        let data = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Ok(data)
    }
}
pub fn path() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    Some(
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("CodexBox")
            .join("pair-v1.dat"),
    )
}
pub fn forget() -> Result<()> {
    crate::boot::forget();
    if let Some(path) = path()
        && path.try_exists()?
    {
        fs::remove_file(path)?;
    }
    Ok(())
}
impl Pair {
    pub fn load(file: &PathBuf) -> Result<Self> {
        let data = fs::read(file)?;
        ensure!(data.len() < 65536, "无效配对记录");
        let p: Self = serde_json::from_slice(&protect(&data, false)?)?;
        ensure!(p.token.len() == 64, "无效凭据");
        Ok(p)
    }
    pub fn save(&self, file: &PathBuf) -> Result<()> {
        let data = protect(&serde_json::to_vec(self)?, true)?;
        fs::create_dir_all(file.parent().unwrap())?;
        let tmp = file.with_extension(format!("{}.tmp", rand::random::<u64>()));
        fs::write(&tmp, data)?;
        fs::rename(tmp, file)?;
        Ok(())
    }
}
#[test]
fn protected_record() {
    let raw = b"fake-test-only";
    let mut encrypted = protect(raw, true).unwrap();
    assert!(!encrypted.windows(raw.len()).any(|x| x == raw));
    assert_eq!(protect(&encrypted, false).unwrap(), raw);
    encrypted[20] ^= 1;
    assert!(protect(&encrypted, false).is_err());
}
