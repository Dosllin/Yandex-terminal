//! Offline QR (byte mode, version 3-L, fixed mask 0). Only the public login page is encoded.
use crate::core::ytm::session::UserCode;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Style},
    widgets::{Block, Clear, Paragraph},
};
const N: usize = 29;
fn mul(mut x: u8, mut y: u8) -> u8 {
    let mut v = 0;
    while y != 0 {
        if y & 1 == 1 {
            v ^= x
        }
        y >>= 1;
        x = (x << 1) ^ if x & 128 != 0 { 0x1d } else { 0 };
    }
    v
}
pub(super) fn code(data: &str) -> Option<[[bool; N]; N]> {
    if data.len() > 53 {
        return None;
    }
    let mut bytes = vec![0x40 | ((data.len() >> 4) as u8)];
    let mut carry = (data.len() as u8) << 4;
    for b in data.bytes() {
        bytes.push(carry | (b >> 4));
        carry = b << 4;
    }
    bytes.push(carry);
    let mut pad = 236;
    while bytes.len() < 55 {
        bytes.push(pad);
        pad ^= 236 ^ 17;
    }
    let mut generator = [0u8; 15];
    generator[14] = 1;
    let mut root = 1;
    for _ in 0..15 {
        for i in 0..15 {
            generator[i] = mul(generator[i], root) ^ generator.get(i + 1).copied().unwrap_or(0);
        }
        root = mul(root, 2)
    }
    let mut ecc = [0u8; 15];
    for &b in &bytes {
        let factor = b ^ ecc[0];
        ecc.rotate_left(1);
        ecc[14] = 0;
        for i in 0..15 {
            ecc[i] ^= mul(generator[i], factor)
        }
    }
    bytes.extend(ecc);
    let mut matrix = [[false; N]; N];
    let mut used = matrix;
    let mut set = |x: usize, y: usize, b| {
        matrix[y][x] = b;
        used[y][x] = true
    };
    for i in 0..N {
        set(6, i, i % 2 == 0);
        set(i, 6, i % 2 == 0)
    }
    for (cx, cy) in [(3, 3), (N - 4, 3), (3, N - 4), (22, 22)] {
        for y in 0..N {
            for x in 0..N {
                let d = x.abs_diff(cx).max(y.abs_diff(cy));
                if cx == 22 {
                    if d <= 2 {
                        set(x, y, d != 1)
                    }
                } else if d <= 4 {
                    set(x, y, d != 2 && d != 4)
                }
            }
        }
    }
    let bit = |i: usize| 0x77c4u16 & (1 << i) != 0;
    for i in 0..6 {
        set(8, i, bit(i))
    }
    set(8, 7, bit(6));
    set(8, 8, bit(7));
    set(7, 8, bit(8));
    for i in 9..15 {
        set(14 - i, 8, bit(i))
    }
    for i in 0..8 {
        set(N - 1 - i, 8, bit(i))
    }
    for i in 8..15 {
        set(8, N - 15 + i, bit(i))
    }
    set(8, N - 8, true);
    let mut col = N - 1;
    let mut pos = 0;
    let mut up = true;
    while col > 0 {
        if col == 6 {
            col = 5
        }
        for i in 0..N {
            let y = if up { N - 1 - i } else { i };
            for x in [col, col - 1] {
                if !used[y][x] {
                    let b = bytes.get(pos / 8).copied().unwrap_or(0) >> (7 - pos % 8) & 1 == 1;
                    matrix[y][x] = b ^ ((x + y) % 2 == 0);
                    pos += 1;
                }
            }
        }
        up = !up;
        col = col.saturating_sub(2)
    }
    debug_assert_eq!(pos, 567);
    Some(matrix)
}
pub(super) fn paint(f: &mut Frame, r: Rect, m: &[[bool; N]; N]) {
    let pixel =
        |x: usize, y: usize| (4..33).contains(&x) && (4..33).contains(&y) && m[y - 4][x - 4];
    for y in 0..19 {
        let line: String = (0..37)
            .map(|x| match (pixel(x, y * 2), pixel(x, y * 2 + 1)) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                _ => ' ',
            })
            .collect();
        f.render_widget(
            Paragraph::new(line).style(Style::new().fg(Color::Black).bg(Color::White)),
            Rect::new(r.x + 1, r.y + 1 + y as u16, 37, 1),
        );
    }
}
pub(super) fn draw(f: &mut Frame, c: &UserCode, area: Rect) -> bool {
    let url = if c.verification_url.contains("://") {
        c.verification_url.clone()
    } else {
        format!("https://{}", c.verification_url)
    };
    let Ok(u) = url::Url::parse(&url) else {
        return false;
    };
    if u.scheme() != "https"
        || !matches!(
            u.host_str(),
            Some(
                "ya.ru"
                    | "yandex.ru"
                    | "passport.yandex.ru"
                    | "oauth.yandex.ru"
                    | "yandex.com"
                    | "oauth.yandex.com"
                    | "passport.yandex.com"
            )
        )
    {
        return false;
    }
    let Some(m) = code(&url) else { return false };
    let w = area.width.min(86);
    let r = Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - 21) / 2,
        w,
        21,
    );
    f.render_widget(Clear, r);
    let gold = Color::Rgb(255, 220, 53);
    f.render_widget(
        Block::bordered()
            .style(Style::new().bg(Color::Rgb(12, 13, 20)).fg(gold))
            .title(" >_ ВХОД В ЯНДЕКС "),
        r,
    );
    paint(f, r, &m);
    let time = c.expires.saturating_sub(c.issued.elapsed().as_secs());
    for (i, s) in [
        (3, "Сканируй телефоном"),
        (5, url.as_str()),
        (8, "Выбери свой профиль"),
        (10, "Введи код"),
        (11, c.user_code.as_str()),
        (14, &format!("Осталось {}:{:02}", time / 60, time % 60)),
        (17, "Esc · отменить"),
    ] {
        f.render_widget(
            Paragraph::new(s).style(Style::new().fg(if i == 11 || i == 3 {
                gold
            } else {
                Color::White
            })),
            Rect::new(r.x + 40, r.y + i, w - 41, 1),
        )
    }
    true
}
#[test]
fn qr_dimensions_and_limits() {
    let m = code("https://ya.ru/device").unwrap();
    // Reference matrix from qrcode-terminal, v3 L, byte mode, mask 0.
    assert_eq!(
        m.map(|row| row.into_iter().fold(0u32, |n, v| n * 2 + u32::from(v))),
        [
            533305727, 273119041, 392027485, 391048797, 390349917, 273188929, 534074751, 1957120,
            502687684, 119957065, 536381639, 421667618, 12652907, 61585865, 333411467, 445242458,
            485909963, 168977901, 274237683, 194912938, 348197872, 2079511, 534476635, 274586906,
            391800307, 391014196, 391154489, 274342146, 534320075
        ]
    );
    assert!(code(&"a".repeat(54)).is_none());
}
