use crate::studio::Options;
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{Read, Write},
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Presence {
    pipe: Option<File>,
    active: String,
    next: Option<Instant>,
    counter: u64,
    pub status: &'static str,
    ready: bool,
    last: String,
}
pub fn valid_id(s: &str) -> bool {
    (17..=20).contains(&s.len())
        && s.bytes().all(|b| b.is_ascii_digit())
        && s.parse::<u64>().is_ok()
}
fn send(pipe: &mut File, op: u32, v: &Value) -> std::io::Result<()> {
    let b = serde_json::to_vec(v)?;
    let mut packet = Vec::with_capacity(b.len() + 8);
    packet.extend(op.to_le_bytes());
    packet.extend((b.len() as u32).to_le_bytes());
    packet.extend(b);
    pipe.write_all(&packet)
}
#[cfg(windows)]
fn available(pipe: &File) -> std::io::Result<u32> {
    use std::{ffi::c_void, os::windows::io::AsRawHandle, ptr::null_mut};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn PeekNamedPipe(
            h: *mut c_void,
            p: *mut u8,
            len: u32,
            n: *mut u32,
            total: *mut u32,
            left: *mut u32,
        ) -> i32;
    }
    let mut total = 0;
    if unsafe {
        PeekNamedPipe(
            pipe.as_raw_handle(),
            null_mut(),
            0,
            null_mut(),
            &mut total,
            null_mut(),
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }
    Ok(total)
}
#[cfg(not(windows))]
fn available(_: &File) -> std::io::Result<u32> {
    Ok(0)
}
impl Presence {
    fn set(&mut self, v: Value) -> std::io::Result<()> {
        self.counter += 1;
        let msg = json!({"cmd":"SET_ACTIVITY","args":{"pid":std::process::id(),"activity":v},"nonce":self.counter.to_string()});
        if let Some(p) = &mut self.pipe {
            send(p, 1, &msg)?
        }
        Ok(())
    }
    pub fn clear(&mut self) {
        if self.ready {
            let _ = self.set(Value::Null);
        }
        self.pipe = None;
        self.ready = false;
        self.last.clear();
        self.active.clear();
        self.next = None;
    }
    fn update(&mut self, client: &str, track: (&str, &str)) -> std::io::Result<()> {
        #[cfg(windows)]
        if self.pipe.is_none() {
            let mut p = (0..10)
                .find_map(|i| {
                    std::fs::OpenOptions::new()
                        .read(true)
                        .write(true)
                        .open(format!(r"\\.\pipe\discord-ipc-{i}"))
                        .ok()
                })
                .ok_or(std::io::ErrorKind::NotConnected)?;
            send(&mut p, 0, &json!({"v":1,"client_id":client}))?;
            self.pipe = Some(p);
            self.active = client.into();
            self.status = "Подключение…";
        }
        if let Some(p) = &mut self.pipe {
            for _ in 0..8 {
                if available(p)? < 8 {
                    break;
                }
                let mut word = [0; 4];
                p.read_exact(&mut word)?;
                let op = u32::from_le_bytes(word);
                p.read_exact(&mut word)?;
                let len = u32::from_le_bytes(word);
                if len > 65536 || available(p)? < len {
                    return Err(std::io::ErrorKind::InvalidData.into());
                }
                let mut buf = vec![0; len as usize];
                p.read_exact(&mut buf)?;
                let msg: Value = serde_json::from_slice(&buf)?;
                if op == 3 {
                    send(p, 4, &msg)?;
                    continue;
                }
                if op == 2 || msg["evt"] == "ERROR" {
                    return Err(std::io::ErrorKind::InvalidInput.into());
                }
                if msg["evt"] == "READY" {
                    self.ready = true;
                }
                if msg["cmd"] == "SET_ACTIVITY" {
                    self.status = "Подключён";
                }
            }
        }
        if self.ready {
            let key = format!("{}\n{}", track.0, track.1);
            if key != self.last {
                let field = |s: &str| {
                    if s.trim().chars().count() < 2 {
                        format!("♫ {s}")
                    } else {
                        s.chars().take(100).collect()
                    }
                };
                self.set(json!({"details":field(track.0),"state":field(track.1),"type":2}))?;
                self.last = key;
                self.status = "Отправлено";
            }
        }
        Ok(())
    }
    pub fn tick(&mut self, o: &Options, track: Option<(&str, &str)>) {
        if !self.active.is_empty() && self.active != o.client {
            self.clear()
        }
        let Some(track) = track.filter(|_| o.discord && valid_id(&o.client)) else {
            if self.pipe.is_some() {
                self.clear()
            }
            self.status = if !o.discord {
                "Выкл"
            } else if !valid_id(&o.client) {
                "Укажи ID"
            } else {
                "Жду трек"
            };
            return;
        };
        if self.next.is_some_and(|t| t > Instant::now()) {
            return;
        }
        if let Err(e) = self.update(&o.client, track) {
            self.clear();
            self.status = if e.kind() == std::io::ErrorKind::InvalidInput {
                "Проверь ID"
            } else {
                "Нет связи"
            };
            self.next = Some(Instant::now() + Duration::from_secs(12));
        } else {
            self.next = Some(Instant::now() + Duration::from_millis(750));
        }
    }
}
impl Drop for Presence {
    fn drop(&mut self) {
        self.clear()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presence_packets_have_track_then_clear_without_a_live_client() {
        let fixture = crate::core::library::tests::TestLibrary::new();
        let path = fixture.0.join("packets");
        let mut rpc = Presence::default();
        rpc.ready = true;
        rpc.pipe = Some(File::create(&path).unwrap());
        rpc.set(json!({"details":"Песня", "state":"Artist"}))
            .unwrap();
        rpc.clear();
        let mut buf = std::fs::read(path).unwrap();
        for clear in [false, true] {
            assert_eq!(u32::from_le_bytes(buf[..4].try_into().unwrap()), 1);
            let len = u32::from_le_bytes(buf[4..8].try_into().unwrap()) as usize;
            let packet: Value = serde_json::from_slice(&buf[8..8 + len]).unwrap();
            assert_eq!(packet["cmd"], "SET_ACTIVITY");
            let activity = &packet["args"]["activity"];
            if clear {
                assert!(activity.is_null());
            } else {
                assert_eq!(activity["details"], "Песня");
            }
            buf.drain(..8 + len);
        }
        assert!(buf.is_empty());
        assert!(!Options::default().discord);
        assert!(!valid_id("not an app id"));
    }
}
