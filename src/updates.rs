//! GitHub Releases. No implicit publisher or arbitrary URL from a web response.
//! A distribution is bound to the immutable repository ID by its publisher.
use crossbeam_channel::{Receiver, bounded};
use ring::digest::{Context, SHA256};
use serde::Deserialize;
use serde_json::Value;
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const MAX: u64 = 192 * 1024 * 1024;
type Result<T> = std::result::Result<T, &'static str>;
#[derive(Clone, Deserialize)]
struct Source {
    repository: String,
    id: u64,
}
#[derive(Clone)]
struct Release {
    version: String,
    url: String,
    hash: String,
    size: u64,
}
enum Done {
    Current,
    Update(Release),
    Ready(Release, PathBuf),
}
#[derive(Default)]
pub struct Updates {
    last: Option<Instant>,
    pending: Option<Receiver<Result<Done>>>,
    release: Option<Release>,
    ready: Option<PathBuf>,
    pub status: String,
}
impl Source {
    fn from_file() -> Result<Self> {
        let exe = std::env::current_exe().map_err(|_| "Нет пути к приложению")?;
        let f = std::fs::File::open(exe.with_file_name("ECHO-updates.json"))
            .map_err(|_| "Канал обновлений пока не опубликован")?;
        let s: Self =
            serde_json::from_reader(f.take(1024)).map_err(|_| "Ошибка ECHO-updates.json")?;
        if !s.valid() {
            return Err("Проверь репозиторий и его ID");
        }
        Ok(s)
    }
    fn valid(&self) -> bool {
        self.id != 0
            && self.repository.split('/').count() == 2
            && self.repository.split('/').all(|part| {
                !matches!(part, "" | "." | "..")
                    && part.len() <= 100
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
            })
    }
    fn check(&self) -> Result<Done> {
        let api = format!("https://api.github.com/repos/{}", self.repository);
        let v = get_json(&format!("{api}/releases/latest"))?;
        if get_json(&api)?["id"].as_u64() != Some(self.id) {
            return Err("ID источника обновлений изменился");
        }
        self.parse(&v)
    }
    fn parse(&self, v: &Value) -> Result<Done> {
        if v["draft"] != false || v["prerelease"] != false {
            return Err("Нужен стабильный выпуск");
        }
        let tag = v["tag_name"].as_str().ok_or("Нет версии")?;
        let version = tag.strip_prefix('v').unwrap_or(tag);
        if semver(version)? <= semver(CURRENT)? {
            return Ok(Done::Current);
        }
        let name = format!("ECHO-{version}-Setup.exe");
        let asset = v["assets"]
            .as_array()
            .and_then(|a| a.iter().find(|x| x["name"] == name))
            .ok_or("В выпуске нет установщика x64")?;
        let hash = asset["digest"]
            .as_str()
            .and_then(|s| s.strip_prefix("sha256:"))
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or("Нет SHA-256 установщика")?;
        let url = format!(
            "https://github.com/{}/releases/download/{tag}/{name}",
            self.repository
        );
        let size = asset["size"]
            .as_u64()
            .filter(|n| (1..=MAX).contains(n))
            .ok_or("Неверный размер установщика")?;
        if asset["browser_download_url"] != url {
            return Err("Неподходящий адрес установщика");
        }
        Ok(Done::Update(Release {
            version: version.into(),
            url,
            hash: hash.to_lowercase(),
            size,
        }))
    }
}
fn semver(v: &str) -> Result<[u32; 3]> {
    let mut parts = v.split('.');
    let mut n = [0; 3];
    for num in &mut n {
        let s = parts.next().ok_or("Неверная версия")?;
        if !s.bytes().all(|b| b.is_ascii_digit()) || s.len() > 1 && s.starts_with('0') {
            return Err("Неверная версия");
        }
        *num = s.parse().map_err(|_| "Неверная версия")?
    }
    if parts.next().is_some() {
        return Err("Неверная версия");
    }
    Ok(n)
}
fn client(seconds: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(seconds)))
        .timeout_per_read(Some(Duration::from_secs(20)))
        .build()
        .into()
}
fn get_json(url: &str) -> Result<Value> {
    let mut res = client(15)
        .get(url)
        .header("User-Agent", "ECHO-Desktop")
        .call()
        .map_err(|_| "GitHub не отвечает")?;
    match res.status().as_u16() {
        200 => serde_json::from_reader(res.body_mut().as_reader().take(2_000_000))
            .map_err(|_| "Неверный ответ GitHub"),
        404 => Err("Публичных выпусков пока нет"),
        _ => Err("GitHub отклонил запрос. Попробуй позже"),
    }
}
fn trusted_redirect(s: &str) -> bool {
    url::Url::parse(s).is_ok_and(|v| {
        v.scheme() == "https"
            && v.username().is_empty()
            && v.password().is_none()
            && v.port().is_none()
            && matches!(
                v.host_str(),
                Some(
                    "release-assets.githubusercontent.com"
                        | "objects.githubusercontent.com"
                        | "github.com"
                )
            )
    })
}
fn verify_copy(mut input: impl Read, mut out: impl Write, release: &Release) -> Result<()> {
    let mut buf = [0; 65536];
    let mut sum = Context::new(&SHA256);
    let mut size = 0;
    loop {
        let n = input
            .read(&mut buf)
            .map_err(|_| "Чтение обновления прервалось")?;
        if n == 0 {
            break;
        }
        size += n as u64;
        if size > release.size {
            return Err("Размер не совпал");
        }
        sum.update(&buf[..n]);
        out.write_all(&buf[..n])
            .map_err(|_| "Нет места для загрузки")?
    }
    let actual: String = sum
        .finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if size != release.size || actual != release.hash {
        return Err("Проверка SHA-256 не пройдена");
    }
    Ok(())
}
fn download(release: Release) -> Result<Done> {
    let agent = client(240);
    let mut url = release.url.clone();
    for _ in 0..4 {
        let mut res = agent
            .get(&url)
            .header("User-Agent", "ECHO-Desktop")
            .header("Accept-Encoding", "identity")
            .call()
            .map_err(|_| "Ошибка загрузки установщика")?;
        if res.status().is_redirection() {
            let new = res
                .headers()
                .get("location")
                .and_then(|h| h.to_str().ok())
                .filter(|v| trusted_redirect(v))
                .ok_or("Неизвестный сервер загрузки")?;
            url = new.to_owned();
            continue;
        }
        if res.status().as_u16() != 200 {
            return Err("Не удалось скачать установщик");
        }
        let dir = std::env::temp_dir().join(format!("ECHO-update-{:032x}", rand::random::<u128>()));
        std::fs::create_dir(&dir).map_err(|_| "Не удалось создать временную папку")?;
        let tmp = dir.join("setup.part");
        let path = dir.join(format!("ECHO-{}-Setup.exe", release.version));
        let attempt = (|| {
            let mut out =
                std::fs::File::create_new(&tmp).map_err(|_| "Нет доступа к временной папке")?;
            verify_copy(res.body_mut().as_reader(), &mut out, &release)?;
            out.sync_all().map_err(|_| "Не удалось записать файл")?;
            drop(out);
            std::fs::rename(&tmp, &path).map_err(|_| "Не удалось сохранить установщик")
        })();
        if let Err(e) = attempt {
            let _ = std::fs::remove_file(tmp);
            let _ = std::fs::remove_dir(dir);
            return Err(e);
        }
        return Ok(Done::Ready(release, path));
    }
    Err("Слишком много перенаправлений")
}
fn launch(path: &Path, r: &Release) -> Result<()> {
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.share_mode(1);
    }
    let f = opts.open(path).map_err(|_| "Установщик недоступен")?;
    verify_copy(&f, std::io::sink(), r)?;
    std::process::Command::new(path)
        .current_dir(path.parent().unwrap())
        .spawn()
        .map_err(|_| "Не удалось открыть мастер")?;
    Ok(())
}
impl Updates {
    pub fn label(&self) -> &'static str {
        if self.pending.is_some() {
            "Дождись завершения"
        } else if self.ready.is_some() {
            "Запустить мастер и закрыть ECHO"
        } else if self.release.is_some() {
            "Скачать и проверить установщик"
        } else {
            "Проверить обновления"
        }
    }
    pub fn step(&mut self) -> bool {
        if self.pending.is_some() {
            return false;
        }
        if let (Some(path), Some(r)) = (&self.ready, &self.release) {
            match launch(path, r) {
                Ok(()) => {
                    self.ready.take();
                    return true;
                }
                Err(e) => {
                    self.status = e.into();
                    self.ready = None
                }
            }
            return false;
        }
        let wanted = self.release.clone();
        self.status = if wanted.is_some() {
            "Загрузка и проверка SHA-256…"
        } else {
            "Проверка версии… "
        }
        .into();
        let (tx, rx) = bounded(1);
        self.pending = Some(rx);
        self.last = Some(Instant::now());
        std::thread::spawn(move || {
            let result = if let Some(r) = wanted {
                download(r)
            } else {
                Source::from_file().and_then(|s| s.check())
            };
            let _ = tx.send(result);
        });
        false
    }
    pub fn tick(&mut self, auto: u8) -> Option<String> {
        if auto != 0
            && self.release.is_none()
            && self.pending.is_none()
            && self
                .last
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(43200))
        {
            self.step();
        }
        match self.pending.as_ref()?.try_recv() {
            Err(crossbeam_channel::TryRecvError::Empty) => return None,
            Ok(Ok(Done::Current)) => {
                self.status = format!("Установлена последняя версия · {CURRENT}")
            }
            Ok(Ok(Done::Update(r))) => {
                self.status = format!(
                    "Доступна ECHO {} · {:.1} МБ",
                    r.version,
                    r.size as f64 / 1048576.
                );
                self.release = Some(r);
                if auto == 2 {
                    self.pending = None;
                    self.step();
                    return Some(self.status.clone());
                }
            }
            Ok(Ok(Done::Ready(r, p))) => {
                self.status = format!("ECHO {} · SHA-256 совпал", r.version);
                self.ready = Some(p);
                self.release = Some(r)
            }
            Ok(Err(e)) => self.status = e.into(),
            Err(_) => self.status = "Проверка прервалась".into(),
        }
        self.pending = None;
        self.release
            .as_ref()
            .map(|_| format!("{} · Ctrl+K → Обновления", self.status))
    }
}
impl Drop for Updates {
    fn drop(&mut self) {
        if let Some(path) = self.ready.take() {
            let _ = std::fs::remove_file(&path);
            if let Some(dir) = path.parent() {
                let _ = std::fs::remove_dir(dir);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_and_newer_only() {
        assert!(semver("3.10.0").unwrap() > semver("3.9.9").unwrap());
        for x in ["../../a", "4.0", "9.2.1-rc", "1.2.3.4", "01.4.0"] {
            assert!(semver(x).is_err())
        }
        assert!(!trusted_redirect("https://github.com.attacker.invalid/a"));
        assert!(!trusted_redirect("http://github.com/test"));
        assert!(trusted_redirect(
            "https://release-assets.githubusercontent.com/file"
        ))
    }
    #[test]
    fn validate_release_and_download() {
        let s = Source {
            repository: "user/project".into(),
            id: 47,
        };
        assert!(s.valid());
        let mut doc = serde_json::json!({"draft":false,"prerelease":false,"tag_name":"v9.2.1","assets":[{
        "name":"ECHO-9.2.1-Setup.exe","size":3,"browser_download_url":"https://github.com/user/project/releases/download/v9.2.1/ECHO-9.2.1-Setup.exe",
        "digest":"sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}]});
        let Done::Update(r) = s.parse(&doc).unwrap() else {
            panic!()
        };
        assert!(verify_copy(&b"abc"[..], Vec::new(), &r).is_ok());
        for bad in ["ab", "abcx", "abd"] {
            assert!(verify_copy(bad.as_bytes(), Vec::new(), &r).is_err())
        }
        doc["assets"][0]["browser_download_url"] = "https://example.invalid/evil".into();
        assert!(s.parse(&doc).is_err());
        doc["tag_name"] = "v1.0.0".into();
        assert!(matches!(s.parse(&doc), Ok(Done::Current)));
        doc["prerelease"] = true.into();
        assert!(s.parse(&doc).is_err())
    }
}
