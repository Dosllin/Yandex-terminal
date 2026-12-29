use super::{model::*, secrets::StoredSession};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Clone, Deserialize)]
pub struct UserCode {
    pub verification_url: String,
    pub user_code: String,
    pub expires: u64,
    #[serde(skip, default = "Instant::now")]
    pub issued: Instant,
}

#[derive(Clone, Default)]
pub enum Session {
    #[default]
    Guest,
    SignedIn(Arc<Account>),
}

pub struct Account {
    pub name: String,
    pub uid: String,
    stored: StoredSession,
    cancel: Arc<AtomicBool>,
}

// Never place credentials in command arguments, environment, logs or URLs.
fn call<T: DeserializeOwned>(
    input: Value,
    cancel: &AtomicBool,
    mut code: impl FnMut(UserCode),
) -> Result<T, String> {
    let bundled = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("runtime/python.exe")))
        .filter(|p| p.is_file());
    let python = std::env::var_os("YM_PYTHON")
        .map(std::path::PathBuf::from)
        .or(bundled)
        .unwrap_or_else(|| {
            if cfg!(windows) {
                "python".into()
            } else {
                "python3".into()
            }
        });
    if cancel.load(Ordering::Acquire) {
        return Err("Запрос отменён".into());
    }
    let mut cmd = Command::new(python);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .args([
            "-I",
            "-B",
            "-X",
            "utf8",
            "-u",
            "-c",
            include_str!("bridge.py"),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Не найден Python. Проверь папку runtime")?;
    let out = child.stdout.take().unwrap();
    let stdin = child.stdin.take().unwrap();
    let limit = if input["op"] == "login" { 320 } else { 55 };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        if serde_json::to_writer(stdin, &input).is_err() {
            return;
        }
        for line in BufReader::new(out).lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let start = Instant::now();
    let result = loop {
        if cancel.load(Ordering::Acquire) || start.elapsed().as_secs() > limit {
            break Err("Запрос отменён или истекло время ожидания".into());
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => {
                let Ok(mut reply) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                if let Some(message) = reply["error"].as_str() {
                    break Err(message.to_string());
                }
                if reply.get("code").is_some() {
                    if let Ok(c) = serde_json::from_value(reply["code"].take()) {
                        code(c);
                    }
                } else if reply.get("result").is_some() {
                    break serde_json::from_value(reply["result"].take())
                        .map_err(|_| "Неожиданный формат ответа Яндекс Музыки".into());
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_) => break Err("Не запустился клиент Яндекс Музыки. Проверь runtime".into()),
        }
    };
    let _ = child.kill();
    let _ = child.wait();
    result
}

impl Session {
    pub fn login(
        cancel: &AtomicBool,
        code: impl FnMut(UserCode),
    ) -> Result<StoredSession, &'static str> {
        call(json!({"op":"login"}), cancel, code)
            .map_err(|_| "Не удалось войти. Проверь сеть и запроси новый код")
    }
    pub fn verify(
        _: &ureq::Agent,
        stored: StoredSession,
        cancel: Arc<AtomicBool>,
    ) -> Result<Self, &'static str> {
        let (name, uid): (String, String) =
            call(json!({"op":"me","token":stored.token}), &cancel, |_| {})
                .map_err(|_| "Не удалось проверить аккаунт. Проверь сеть или войди заново")?;
        Ok(Self::SignedIn(Arc::new(Account {
            name,
            uid,
            stored,
            cancel,
        })))
    }
    pub fn stored(&self) -> Option<StoredSession> {
        match self {
            Self::SignedIn(a) => Some(a.stored.clone()),
            _ => None,
        }
    }
    pub fn label(&self) -> String {
        match self {
            Self::SignedIn(a) => a.name.clone(),
            _ => "Гость · войди по коду".into(),
        }
    }
    pub fn profile_label(&self) -> String {
        match self {
            Self::SignedIn(a) if !a.uid.is_empty() && a.uid.bytes().all(|c| c.is_ascii_digit()) => {
                let suffix = &a.uid[a.uid.len().saturating_sub(4)..];
                format!("ID …{suffix} · {}", a.name)
            }
            _ => self.label(),
        }
    }

    pub fn guest(&self) -> bool {
        matches!(self, Self::Guest)
    }
    pub fn signed_in(&self) -> bool {
        !self.guest() && self.active()
    }
    pub fn writable(&self) -> bool {
        self.signed_in()
    }
    pub fn active(&self) -> bool {
        match self {
            Self::SignedIn(a) => !a.cancel.load(Ordering::Acquire),
            _ => true,
        }
    }
    pub fn cancel(&self) {
        if let Self::SignedIn(a) = self {
            a.cancel.store(true, Ordering::Release);
        }
    }
    pub fn request<T: DeserializeOwned>(&self, mut input: Value) -> Result<T, String> {
        match self {
            Self::Guest => call(input, &AtomicBool::new(false), |_| {}),
            Self::SignedIn(a) => {
                input["token"] = json!(a.stored.token);
                call(input, &a.cancel, |_| {})
            }
        }
    }
    pub fn page(
        &self,
        _: &ureq::Agent,
        target: &BrowseTarget,
        next: Option<&Continuation>,
    ) -> Result<YtmPage, YtmShelfStatus> {
        self.request(json!({"op":"page","target":target,"next":next}))
            .map_err(YtmShelfStatus::Failed)
    }
    pub fn playlists(
        &self,
        agent: &ureq::Agent,
    ) -> Result<Vec<(String, BrowseTarget)>, YtmShelfStatus> {
        let _ = agent;
        self.request(json!({"op":"editable"}))
            .map_err(YtmShelfStatus::Failed)
    }
    pub fn edit(
        &self,
        _: &ureq::Agent,
        mutation: &Mutation,
        _: Option<HashSet<String>>,
    ) -> EditResult {
        match self.request::<bool>(json!({"op":"edit","mutation":mutation})) {
            Ok(true) => {
                super::worker::invalidate();
                EditResult::Confirmed
            }
            Ok(false) => EditResult::Uncertain(HashSet::new()),
            Err(e) => EditResult::Failed(YtmShelfStatus::Failed(e)),
        }
    }
    #[cfg(test)]
    pub(crate) fn fixture_account(name: &str) -> Self {
        Self::SignedIn(Arc::new(Account {
            name: name.into(),
            uid: String::new(),
            stored: StoredSession {
                token: String::new(),
            },
            cancel: Arc::default(),
        }))
    }
}
pub enum EditResult {
    Confirmed,
    Uncertain(HashSet<String>),
    Failed(YtmShelfStatus),
}

#[cfg(test)]
#[test]
fn guest_home_via_python_pipe() {
    let page = Session::Guest
        .page(&ureq::Agent::new_with_defaults(), &BrowseTarget::Home, None)
        .unwrap();
    assert!(matches!(
        page.shelves[0].items[0],
        YtmItem::Collection {
            target: BrowseTarget::Explore,
            ..
        }
    ));
}
