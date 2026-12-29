use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
#[cfg(not(windows))]
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize, Deserialize)]
pub struct StoredSession {
    pub token: String,
}

pub struct SecretStore(PathBuf);

impl SecretStore {
    pub fn new(directory: &Path) -> Self {
        Self(directory.join("yandex-session"))
    }

    pub fn load(&self) -> io::Result<Option<StoredSession>> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            match fs::symlink_metadata(&self.0) {
                Ok(metadata)
                    if !metadata.is_file() || metadata.permissions().mode() & 0o077 != 0 =>
                {
                    return Err(io::Error::other("Небезопасные права файла сессии"));
                }
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
                Err(error) => return Err(error),
            }
        }
        let bytes = match fs::read(&self.0) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        #[cfg(windows)]
        let bytes = dpapi(&bytes, false)?;
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| io::Error::other("Повреждён файл сессии Яндекс"))
    }

    pub fn save(&self, session: &StoredSession, persist: bool) -> io::Result<()> {
        if !cfg!(windows) && !persist {
            return self.clear();
        }
        let bytes =
            serde_json::to_vec(session).map_err(|_| io::Error::other("Сохранение сессии"))?;
        #[cfg(windows)]
        return crate::config::atomic_write(&self.0, &dpapi(&bytes, true)?);
        #[cfg(not(windows))]
        {
            let parent = self.0.parent().expect("secret directory");
            fs::create_dir_all(parent)?;
            let temp = PrivateDir::in_directory(parent)?;
            let path = temp.path();
            write_private(&path, &bytes)?;
            fs::rename(path, &self.0)
        }
    }

    pub fn clear(&self) -> io::Result<()> {
        match fs::remove_file(&self.0) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

#[cfg(not(windows))]
pub struct PrivateDir(PathBuf);

#[cfg(not(windows))]
impl PrivateDir {
    fn in_directory(parent: &Path) -> io::Result<Self> {
        let path = parent.join(format!("music-cli-{:032x}", rand::random::<u128>()));
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new().mode(0o700).create(&path)?;
        }
        #[cfg(not(unix))]
        fs::create_dir(&path)?;
        Ok(Self(path))
    }

    pub fn path(&self) -> PathBuf {
        self.0.join("session.txt")
    }
}

#[cfg(not(windows))]
impl Drop for PrivateDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(not(windows))]
pub fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(windows)]
fn dpapi(input: &[u8], protect: bool) -> io::Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: input.len().try_into().map_err(io::Error::other)?,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    // DPAPI reads the input blob and allocates output with LocalAlloc.
    let ok = unsafe {
        if protect {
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
        }
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    // DPAPI owns the allocation until LocalFree.
    let bytes = unsafe {
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        bytes
    };
    Ok(bytes)
}

#[cfg(all(test, windows))]
#[test]
fn windows_session_roundtrip() {
    let secret = b"dummy-test-token";
    let data = dpapi(secret, true).unwrap();
    assert!(!data.windows(secret.len()).any(|w| w == secret));
    assert_eq!(dpapi(&data, false).unwrap(), secret);
}
