use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};

/// Common amateur bands, used to infer a band from an ADIF frequency.
const BAND_RANGES: &[(&str, f64, f64)] = &[
    ("160m", 1.800, 2.000),
    ("80m", 3.500, 4.000),
    ("60m", 5.300, 5.405),
    ("40m", 7.000, 7.300),
    ("30m", 10.100, 10.150),
    ("20m", 14.000, 14.350),
    ("17m", 18.068, 18.168),
    ("15m", 21.000, 21.450),
    ("12m", 24.890, 24.990),
    ("10m", 28.000, 29.700),
    ("6m", 50.000, 54.000),
    ("2m", 144.000, 148.000),
    ("70cm", 420.000, 450.000),
    ("23cm", 1240.000, 1300.000),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QslStatus {
    #[default]
    Unsent,
    Sent,
    Confirmed,
}

impl QslStatus {
    pub const ALL: [Self; 3] = [Self::Unsent, Self::Sent, Self::Confirmed];

    pub fn label(self) -> &'static str {
        match self {
            Self::Unsent => "未发送",
            Self::Sent => "已发卡",
            Self::Confirmed => "已确认",
        }
    }

    /// Best-effort mapping from the two ADIF QSL flags.
    pub fn from_adif(sent: &str, received: &str) -> Self {
        let received = received.trim().to_ascii_uppercase();
        if matches!(received.as_str(), "Y" | "V" | "I") {
            return Self::Confirmed;
        }

        let sent = sent.trim().to_ascii_uppercase();
        if matches!(sent.as_str(), "Y" | "Q" | "I") {
            return Self::Sent;
        }

        Self::Unsent
    }

    pub fn adif_flags(self) -> (&'static str, &'static str) {
        match self {
            Self::Unsent => ("N", "N"),
            Self::Sent => ("Y", "N"),
            Self::Confirmed => ("Y", "Y"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Qso {
    pub id: u64,
    pub utc: DateTime<Utc>,
    pub callsign: String,
    pub band: String,
    pub frequency_mhz: Option<f64>,
    pub mode: String,
    pub rst_sent: String,
    pub rst_received: String,
    pub power_w: Option<f64>,
    pub grid_square: String,
    pub qth: String,
    pub rig: String,
    pub antenna: String,
    pub qsl_status: QslStatus,
    pub notes: String,
}

impl Qso {
    pub fn utc_date(&self) -> String {
        self.utc.format("%Y-%m-%d").to_string()
    }

    pub fn utc_time(&self) -> String {
        self.utc.format("%H:%M:%S").to_string()
    }

    pub fn frequency_display(&self) -> String {
        self.frequency_mhz
            .map(format_frequency)
            .unwrap_or_else(|| "—".to_owned())
    }

    pub fn power_display(&self) -> String {
        self.power_w
            .map(format_power)
            .unwrap_or_else(|| "—".to_owned())
    }

    pub fn rst_display(&self) -> String {
        match (self.rst_sent.is_empty(), self.rst_received.is_empty()) {
            (true, true) => "—".to_owned(),
            (false, true) => self.rst_sent.clone(),
            (true, false) => self.rst_received.clone(),
            (false, false) => format!("{} / {}", self.rst_sent, self.rst_received),
        }
    }

    pub fn matches(&self, raw_query: &str) -> bool {
        let query = raw_query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }

        let haystack = format!(
            "{} {} {} {} {} {} {} {} {} {} {} {} {} {}",
            self.utc_date(),
            self.utc_time(),
            self.callsign,
            self.band,
            self.frequency_display(),
            self.mode,
            self.rst_sent,
            self.rst_received,
            self.power_display(),
            self.grid_square,
            self.qth,
            self.rig,
            self.antenna,
            self.notes,
        )
        .to_lowercase();

        query.split_whitespace().all(|term| haystack.contains(term))
    }
}

/// Editable string representation of a QSO. Parsing and validation live here so
/// the same rules can be reused by a future mobile front end.
#[derive(Clone, Debug)]
pub struct QsoForm {
    pub utc_date: String,
    pub utc_time: String,
    pub callsign: String,
    pub band: String,
    pub frequency_mhz: String,
    pub mode: String,
    pub rst_sent: String,
    pub rst_received: String,
    pub power_w: String,
    pub grid_square: String,
    pub qth: String,
    pub rig: String,
    pub antenna: String,
    pub qsl_status: QslStatus,
    pub notes: String,
}

impl QsoForm {
    pub fn new(now: DateTime<Utc>) -> Self {
        Self {
            utc_date: now.format("%Y-%m-%d").to_string(),
            utc_time: now.format("%H:%M:%S").to_string(),
            callsign: String::new(),
            band: String::new(),
            frequency_mhz: String::new(),
            mode: String::new(),
            rst_sent: String::new(),
            rst_received: String::new(),
            power_w: String::new(),
            grid_square: String::new(),
            qth: String::new(),
            rig: String::new(),
            antenna: String::new(),
            qsl_status: QslStatus::Unsent,
            notes: String::new(),
        }
    }

    pub fn from_qso(qso: &Qso) -> Self {
        Self {
            utc_date: qso.utc_date(),
            utc_time: qso.utc_time(),
            callsign: qso.callsign.clone(),
            band: qso.band.clone(),
            frequency_mhz: qso.frequency_mhz.map(format_frequency).unwrap_or_default(),
            mode: qso.mode.clone(),
            rst_sent: qso.rst_sent.clone(),
            rst_received: qso.rst_received.clone(),
            power_w: qso.power_w.map(format_power).unwrap_or_default(),
            grid_square: qso.grid_square.clone(),
            qth: qso.qth.clone(),
            rig: qso.rig.clone(),
            antenna: qso.antenna.clone(),
            qsl_status: qso.qsl_status,
            notes: qso.notes.clone(),
        }
    }

    /// Validate and convert to a QSO. `id` may be zero for a new record; the
    /// store assigns the real identifier.
    pub fn validate(self, id: u64) -> Result<Qso, String> {
        let date = NaiveDate::parse_from_str(self.utc_date.trim(), "%Y-%m-%d")
            .map_err(|_| "UTC 日期格式应为 YYYY-MM-DD。".to_owned())?;
        let time = parse_utc_time(self.utc_time.trim())
            .ok_or_else(|| "UTC 时间格式应为 HH:MM 或 HH:MM:SS。".to_owned())?;

        let callsign = self
            .callsign
            .trim()
            .chars()
            .filter(|ch| !ch.is_whitespace())
            .collect::<String>()
            .to_uppercase();
        if callsign.is_empty() {
            return Err("请填写对方呼号。".to_owned());
        }

        let mut band = self.band.trim().to_lowercase().replace(' ', "");
        if band.chars().all(|ch| ch.is_ascii_digit()) && !band.is_empty() {
            band.push('m');
        }
        if band.is_empty() {
            return Err("请填写波段，例如 20m 或 70cm。".to_owned());
        }

        let mode = self.mode.trim().to_uppercase();
        if mode.is_empty() {
            return Err("请填写模式，例如 SSB、CW 或 FT8。".to_owned());
        }

        let frequency_mhz = parse_optional_number(&self.frequency_mhz, "频率", true)?;
        let power_w = parse_optional_number(&self.power_w, "功率", true)?;

        let utc = date.and_time(time).and_utc();

        Ok(Qso {
            id,
            utc,
            callsign,
            band,
            frequency_mhz,
            mode,
            rst_sent: self.rst_sent.trim().to_owned(),
            rst_received: self.rst_received.trim().to_owned(),
            power_w,
            grid_square: self.grid_square.trim().to_uppercase(),
            qth: self.qth.trim().to_owned(),
            rig: self.rig.trim().to_owned(),
            antenna: self.antenna.trim().to_owned(),
            qsl_status: self.qsl_status,
            notes: self.notes.trim().replace(['\r', '\n'], " "),
        })
    }
}

fn parse_utc_time(value: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(value, "%H:%M:%S")
        .or_else(|_| NaiveTime::parse_from_str(value, "%H:%M"))
        .ok()
}

fn parse_optional_number(raw: &str, label: &str, positive: bool) -> Result<Option<f64>, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Ok(None);
    }

    let number = value
        .parse::<f64>()
        .map_err(|_| format!("{label}应为数字。"))?;
    if !number.is_finite() || (positive && number <= 0.0) {
        return Err(format!("{label}应为正数。"));
    }

    Ok(Some(number))
}

pub fn format_frequency(value: f64) -> String {
    trim_decimal(format!("{value:.6}"))
}

pub fn format_power(value: f64) -> String {
    trim_decimal(format!("{value:.3}"))
}

fn trim_decimal(mut value: String) -> String {
    if value.contains('.') {
        while value.ends_with('0') {
            value.pop();
        }
        if value.ends_with('.') {
            value.pop();
        }
    }
    value
}

pub fn band_from_frequency(frequency_mhz: f64) -> Option<&'static str> {
    BAND_RANGES
        .iter()
        .find(|(_, low, high)| (*low..=*high).contains(&frequency_mhz))
        .map(|(band, _, _)| *band)
}

/// Keep imported free text on a single line, matching the editor's capabilities.
pub fn inline_text(value: &str) -> String {
    value
        .replace("\r\n", " ")
        .replace(['\r', '\n'], " ")
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn form() -> QsoForm {
        QsoForm {
            utc_date: "2026-12-13".into(),
            utc_time: "08:09:10".into(),
            callsign: " jh1abc/p ".into(),
            band: "20M".into(),
            frequency_mhz: "14.0740".into(),
            mode: "ft8".into(),
            rst_sent: "-10".into(),
            rst_received: "-12".into(),
            power_w: "25.0".into(),
            grid_square: "pm95xr".into(),
            qth: "Tokyo".into(),
            rig: "IC-7300".into(),
            antenna: "Dipole".into(),
            qsl_status: QslStatus::Sent,
            notes: "  first contact  ".into(),
        }
    }

    #[test]
    fn validates_and_normalizes_a_form() {
        let qso = form().validate(0).unwrap();
        assert_eq!(qso.callsign, "JH1ABC/P");
        assert_eq!(qso.band, "20m");
        assert_eq!(qso.mode, "FT8");
        assert_eq!(qso.grid_square, "PM95XR");
        assert_eq!(qso.frequency_mhz, Some(14.074));
        assert_eq!(qso.power_w, Some(25.0));
        assert_eq!(qso.notes, "first contact");
        assert_eq!(
            qso.utc,
            Utc.with_ymd_and_hms(2026, 12, 13, 8, 9, 10).unwrap()
        );
    }

    #[test]
    fn accepts_short_utc_time() {
        let mut form = form();
        form.utc_time = "08:09".into();
        assert_eq!(form.validate(0).unwrap().utc_time(), "08:09:00");
    }

    #[test]
    fn rejects_bad_fields() {
        let mut bad = form();
        bad.callsign.clear();
        assert!(bad.validate(0).unwrap_err().contains("呼号"));

        let mut bad = form();
        bad.utc_date = "13/12/2026".into();
        assert!(bad.validate(0).unwrap_err().contains("UTC 日期"));

        let mut bad = form();
        bad.frequency_mhz = "14,1".into();
        assert!(bad.validate(0).unwrap_err().contains("频率"));

        let mut bad = form();
        bad.band = "  ".into();
        assert!(bad.validate(0).unwrap_err().contains("波段"));
    }

    #[test]
    fn numeric_band_gets_a_meter_suffix() {
        let mut form = form();
        form.band = "70".into();
        assert_eq!(form.validate(0).unwrap().band, "70m");
    }

    #[test]
    fn search_matches_any_field_and_all_terms() {
        let qso = form().validate(1).unwrap();
        assert!(qso.matches(""));
        assert!(qso.matches("jh1abc"));
        assert!(qso.matches("ft8 14.074"));
        assert!(qso.matches("tokyo dipole"));
        assert!(!qso.matches("berlin"));
        assert!(!qso.matches("ft8 berlin"));
    }

    #[test]
    fn qsl_status_maps_to_adif() {
        assert_eq!(QslStatus::from_adif("N", "Y"), QslStatus::Confirmed);
        assert_eq!(QslStatus::from_adif("Y", "N"), QslStatus::Sent);
        assert_eq!(QslStatus::from_adif("N", "N"), QslStatus::Unsent);
        assert_eq!(QslStatus::Sent.adif_flags(), ("Y", "N"));
    }

    #[test]
    fn frequency_maps_to_band() {
        assert_eq!(band_from_frequency(14.074), Some("20m"));
        assert_eq!(band_from_frequency(144.39), Some("2m"));
        assert_eq!(band_from_frequency(100.0), None);
    }
}
