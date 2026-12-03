//! Zabbix severity levels: ONE place for their names and colours (user decision 2026-11-30:
//! Thai and English names must match everywhere in the project).
//!
//! | level | English        | ไทย            | colour      |
//! |-------|----------------|----------------|-------------|
//! | 0     | Not classified | ระบุไม่ได้       | white       |
//! | 1     | Information    | แจ้งเตือนข้อมูล   | blue        |
//! | 2     | Warning        | คำเตือน         | yellow      |
//! | 3     | Average        | ปานกลาง        | orange      |
//! | 4     | High           | รุนแรง          | red         |
//! | 5     | Disaster       | ภัยพิบัติ         | black       |

pub const EN: [&str; 6] = ["Not classified", "Information", "Warning", "Average", "High", "Disaster"];
pub const TH: [&str; 6] = ["ระบุไม่ได้", "แจ้งเตือนข้อมูล", "คำเตือน", "ปานกลาง", "รุนแรง", "ภัยพิบัติ"];
/// Zabbix frontend colours (hex without '#').
pub const COLOR_HEX: [&str; 6] = ["FFFFFF", "2196F3", "FDD835", "FB8C00", "E53935", "000000"];
pub const EMOJI: [&str; 6] = ["⚪", "🔵", "🟡", "🟠", "🔴", "⚫"];

fn idx(level: i64) -> usize {
    level.clamp(0, 5) as usize
}

/// "ภัยพิบัติ (Disaster)": the name shown to people (Zabbix, Discord, reports).
pub fn label(level: i64) -> String {
    let i = idx(level);
    format!("{} ({})", TH[i], EN[i])
}

pub fn th(level: i64) -> &'static str {
    TH[idx(level)]
}

pub fn emoji(level: i64) -> &'static str {
    EMOJI[idx(level)]
}

/// Discord embed colour. Discord treats 0x000000 as "no colour", so black is 0x010101.
pub fn discord_color(level: i64) -> u32 {
    let c = u32::from_str_radix(COLOR_HEX[idx(level)], 16).unwrap_or(0);
    if c == 0 { 0x010101 } else { c }
}

/// Information (1) is not a problem (user decision 2026-12-01: "การแจ้งเตือนข้อมูลจะไม่ใช่การเกิด
/// ปัญหา ให้ใช้คำว่า แจ้งเตือนข้อมูล"). People see it as แจ้งเตือนข้อมูล, never as ปัญหา.
pub const INFO: i64 = 1;

pub fn is_info(level: i64) -> bool {
    level == INFO
}

/// Level from a number or an English/Thai name (also "ไทย (English)"); None if unknown.
pub fn level_of(text: &str) -> Option<i64> {
    let t = text.trim();
    if let Ok(n) = t.parse::<i64>() {
        return (0..=5).contains(&n).then_some(n);
    }
    let low = t.to_lowercase();
    (0..6).find(|&i| low == EN[i].to_lowercase() || t == TH[i] || t == label(i as i64)
        || low == EN[i].to_lowercase().replace(' ', "_")).map(|i| i as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_colours() {
        assert_eq!(label(5), "ภัยพิบัติ (Disaster)");
        assert_eq!(label(0), "ระบุไม่ได้ (Not classified)");
        assert_eq!(discord_color(5), 0x010101);
        assert_eq!(discord_color(0), 0xFFFFFF);
        assert_eq!(level_of("High"), Some(4));
        assert_eq!(level_of("not_classified"), Some(0));
        assert_eq!(level_of("รุนแรง (High)"), Some(4));
        assert_eq!(level_of("3"), Some(3));
        assert_eq!(level_of("x"), None);
    }
}
