use std::collections::HashMap;

use anyhow::{Context, Result, bail};
use chrono::{NaiveDate, NaiveTime, TimeZone, Utc};

use crate::model::{
    QslStatus, Qso, band_from_frequency, format_frequency, format_power, inline_text,
};

const MAX_WARNINGS: usize = 40;

#[derive(Debug, Default)]
pub struct ImportOutcome {
    pub qsos: Vec<Qso>,
    pub skipped: usize,
    pub warnings: Vec<String>,
}

/// Serialize the full log as ADIF 3.1.4. Values are UTF-8; byte lengths are
/// emitted for data specifiers, which keeps non-ASCII notes parseable.
pub fn export_adi(qsos: &[Qso]) -> String {
    let mut records: Vec<&Qso> = qsos.iter().collect();
    records.sort_by_key(|qso| (qso.utc, qso.id));

    let mut output = String::new();
    output.push_str("SimQSO ADIF export\n");
    push_field(&mut output, "ADIF_VER", "3.1.4");
    push_field(&mut output, "PROGRAMID", "SimQSO");
    push_field(&mut output, "PROGRAMVERSION", crate::APP_VERSION);
    output.push_str("<EOH>\n\n");

    for qso in records {
        push_field(
            &mut output,
            "QSO_DATE",
            &qso.utc.format("%Y%m%d").to_string(),
        );
        push_field(
            &mut output,
            "TIME_ON",
            &qso.utc.format("%H%M%S").to_string(),
        );
        push_field(&mut output, "CALL", &qso.callsign);
        push_field(&mut output, "BAND", &qso.band);
        if let Some(frequency) = qso.frequency_mhz {
            push_field(&mut output, "FREQ", &format_frequency(frequency));
        }
        push_field(&mut output, "MODE", &qso.mode);
        push_field(&mut output, "RST_SENT", &qso.rst_sent);
        push_field(&mut output, "RST_RCVD", &qso.rst_received);
        if let Some(power) = qso.power_w {
            push_field(&mut output, "TX_PWR", &format_power(power));
        }
        push_field(&mut output, "GRIDSQUARE", &qso.grid_square);
        push_field(&mut output, "QTH", &qso.qth);
        push_field(&mut output, "MY_RIG", &qso.rig);
        push_field(&mut output, "MY_ANTENNA", &qso.antenna);
        let (qsl_sent, qsl_received) = qso.qsl_status.adif_flags();
        push_field(&mut output, "QSL_SENT", qsl_sent);
        push_field(&mut output, "QSL_RCVD", qsl_received);
        push_field(&mut output, "NOTES", &qso.notes);
        output.push_str("<EOR>\n\n");
    }

    output
}

fn push_field(output: &mut String, name: &str, value: &str) {
    if value.is_empty() {
        return;
    }

    output.push('<');
    output.push_str(name);
    output.push(':');
    output.push_str(&value.len().to_string());
    output.push('>');
    output.push_str(value);
    output.push('\n');
}

/// Parse an ADIF (`.adi`) file. Invalid records are skipped and reported rather
/// than failing the whole import. Header fields are ignored.
pub fn import_adi(input: &str) -> Result<ImportOutcome> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut outcome = ImportOutcome::default();
    let mut fields: HashMap<String, String> = HashMap::new();
    let mut position = 0;
    let mut record_number = 0usize;

    while let Some(relative_tag_start) = input[position..].find('<') {
        let tag_start = position + relative_tag_start;
        let Some(relative_tag_end) = input[tag_start..].find('>') else {
            bail!("ADIF 标签在字节 {tag_start} 处没有结束符。");
        };
        let tag_end = tag_start + relative_tag_end;
        let spec = &input[tag_start + 1..tag_end];
        let (name, length) = parse_tag_header(spec);

        if name == "EOR" {
            record_number += 1;
            if !fields.is_empty() {
                import_record(&fields, record_number, &mut outcome);
                fields.clear();
            }
            position = tag_end + 1;
            continue;
        }

        if name == "EOH" {
            fields.clear();
            position = tag_end + 1;
            continue;
        }

        if name.is_empty() {
            position = tag_end + 1;
            continue;
        }

        let value_start = tag_end + 1;
        let (value_end, next_position) = read_field_value(input, value_start, length)
            .with_context(|| format!("读取 ADIF 字段 {name} 失败"))?;
        let value = &input[value_start..value_end];
        fields.insert(name, value.trim().to_owned());
        position = next_position;
    }

    // Some loggers omit the final <EOR>. Keep the last complete record when
    // enough identifying data is present.
    if !fields.is_empty() && fields.contains_key("CALL") {
        record_number += 1;
        import_record(&fields, record_number, &mut outcome);
    }

    Ok(outcome)
}

fn parse_tag_header(spec: &str) -> (String, Option<usize>) {
    let mut parts = spec.split(':');
    let name = parts.next().unwrap_or_default().trim().to_ascii_uppercase();
    let length = parts.next().and_then(|part| part.trim().parse().ok());
    (name, length)
}

fn read_field_value(
    input: &str,
    value_start: usize,
    length: Option<usize>,
) -> Result<(usize, usize)> {
    if value_start > input.len() {
        bail!("字段值起点超出文件长度");
    }

    if let Some(length) = length {
        let byte_end = value_start
            .checked_add(length)
            .filter(|end| *end <= input.len());
        let char_end = char_index_after(input, value_start, length);
        let end = match (byte_end, char_end) {
            (Some(byte_end), Some(char_end)) if byte_end != char_end => {
                if input.is_char_boundary(byte_end) && points_at_tag_or_end(input, byte_end) {
                    byte_end
                } else if input.is_char_boundary(char_end) && points_at_tag_or_end(input, char_end)
                {
                    char_end
                } else if input.is_char_boundary(byte_end) {
                    byte_end
                } else {
                    char_end
                }
            }
            (Some(byte_end), _) if input.is_char_boundary(byte_end) => byte_end,
            (_, Some(char_end)) => char_end,
            _ => bail!("字段长度 {length} 超出文件范围"),
        };
        if !input.is_char_boundary(end) {
            bail!("字段长度落在 UTF-8 字符中间");
        }
        Ok((end, end))
    } else {
        let end = input[value_start..]
            .find('<')
            .map(|offset| value_start + offset)
            .unwrap_or(input.len());
        Ok((end, end))
    }
}

fn char_index_after(input: &str, start: usize, chars: usize) -> Option<usize> {
    if start > input.len() || !input.is_char_boundary(start) {
        return None;
    }
    input[start..]
        .char_indices()
        .nth(chars)
        .map(|(i, _)| start + i)
        .or(Some(input.len()))
}

fn points_at_tag_or_end(input: &str, end: usize) -> bool {
    let rest = input[end..].trim_start();
    rest.is_empty() || rest.starts_with('<')
}

fn import_record(
    fields: &HashMap<String, String>,
    record_number: usize,
    outcome: &mut ImportOutcome,
) {
    match qso_from_fields(fields) {
        Ok((qso, warnings)) => {
            outcome.qsos.push(qso);
            for warning in warnings {
                push_warning(outcome, format!("第 {record_number} 条记录：{warning}"));
            }
        }
        Err(reason) => {
            outcome.skipped += 1;
            push_warning(
                outcome,
                format!("第 {record_number} 条记录已跳过：{reason}"),
            );
        }
    }
}

fn qso_from_fields(fields: &HashMap<String, String>) -> Result<(Qso, Vec<String>), String> {
    let mut warnings = Vec::new();
    let get = |name: &str| {
        fields
            .get(name)
            .map(|value| inline_text(value))
            .unwrap_or_default()
    };

    let callsign = get("CALL").to_uppercase();
    if callsign.is_empty() {
        return Err("缺少呼号 CALL。".to_owned());
    }

    let raw_date = get("QSO_DATE");
    if raw_date.is_empty() {
        return Err("缺少 UTC 日期 QSO_DATE。".to_owned());
    }
    let date = NaiveDate::parse_from_str(&raw_date, "%Y%m%d")
        .map_err(|_| format!("UTC 日期 {raw_date} 无法解析。"))?;

    let raw_time = get("TIME_ON");
    let time = if raw_time.is_empty() {
        NaiveTime::from_hms_opt(0, 0, 0).unwrap()
    } else {
        NaiveTime::parse_from_str(&raw_time, "%H%M%S")
            .or_else(|_| NaiveTime::parse_from_str(&raw_time, "%H%M"))
            .map_err(|_| format!("UTC 时间 {raw_time} 无法解析。"))?
    };

    let frequency_mhz = match get("FREQ").as_str() {
        "" => None,
        raw => match raw.parse::<f64>() {
            Ok(value) if value.is_finite() && value > 0.0 => Some(value),
            _ => {
                warnings.push(format!("频率 {raw} 无效，已留空。"));
                None
            }
        },
    };

    let power_w = match get("TX_PWR").as_str() {
        "" => None,
        raw => match raw.parse::<f64>() {
            Ok(value) if value.is_finite() && value > 0.0 => Some(value),
            _ => {
                warnings.push(format!("功率 {raw} 无效，已留空。"));
                None
            }
        },
    };

    let mut band = get("BAND").to_lowercase().replace(' ', "");
    if band.is_empty()
        && let Some(inferred) = frequency_mhz.and_then(band_from_frequency)
    {
        band = inferred.to_owned();
    }

    let mut mode = get("MODE");
    if mode.is_empty() {
        mode = get("SUBMODE");
    }
    let mode = mode.trim().to_uppercase();

    let qsl_status = QslStatus::from_adif(&get("QSL_SENT"), &get("QSL_RCVD"));
    let notes = {
        let notes = get("NOTES");
        if notes.is_empty() {
            get("COMMENT")
        } else {
            notes
        }
    };
    let rig = {
        let rig = get("MY_RIG");
        if rig.is_empty() { get("RIG") } else { rig }
    };
    let antenna = {
        let antenna = get("MY_ANTENNA");
        if antenna.is_empty() {
            get("ANTENNA")
        } else {
            antenna
        }
    };

    let qso = Qso {
        id: 0,
        utc: Utc.from_utc_datetime(&date.and_time(time)),
        callsign,
        band,
        frequency_mhz,
        mode,
        rst_sent: get("RST_SENT"),
        rst_received: get("RST_RCVD"),
        power_w,
        grid_square: get("GRIDSQUARE").to_uppercase(),
        qth: get("QTH"),
        rig,
        antenna,
        qsl_status,
        notes,
    };

    Ok((qso, warnings))
}

fn push_warning(outcome: &mut ImportOutcome, warning: String) {
    if outcome.warnings.len() < MAX_WARNINGS {
        outcome.warnings.push(warning);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::QsoForm;

    fn sample_qso(id: u64, callsign: &str) -> Qso {
        let mut form = QsoForm::new(Utc.with_ymd_and_hms(2026, 12, 13, 8, 9, 10).unwrap());
        form.callsign = callsign.into();
        form.band = "20m".into();
        form.frequency_mhz = "14.074".into();
        form.mode = "FT8".into();
        form.rst_sent = "-10".into();
        form.rst_received = "-12".into();
        form.power_w = "25".into();
        form.grid_square = "PM95XR".into();
        form.qth = "Tokyo".into();
        form.rig = "IC-7300".into();
        form.antenna = "Dipole".into();
        form.qsl_status = QslStatus::Sent;
        form.notes = "QSL via bureau <bureau> — 73".into();
        form.validate(id).unwrap()
    }

    #[test]
    fn round_trips_extended_fields() {
        let original = sample_qso(7, "JH1ABC/P");
        let adif = export_adi(std::slice::from_ref(&original));
        let imported = import_adi(&adif).unwrap();

        assert_eq!(imported.skipped, 0);
        assert_eq!(imported.qsos.len(), 1);
        let mut expected = original.clone();
        expected.id = 0;
        assert_eq!(imported.qsos[0], expected);
        assert!(imported.warnings.is_empty());
    }

    #[test]
    fn parses_tags_without_lengths_and_infers_band() {
        let input = "<ADIF_VER:5>3.1.4 <EOH>\n\
            <call:5>ja1xx <qso_date:8>20260101 <time_on:4>1209 \
            <freq:6>144.39 <mode:2>FM <rst_sent:2>59 <eor>\n";
        let imported = import_adi(input).unwrap();
        assert_eq!(imported.qsos.len(), 1);
        let qso = &imported.qsos[0];
        assert_eq!(qso.callsign, "JA1XX");
        assert_eq!(qso.band, "2m");
        assert_eq!(qso.utc_time(), "12:09:00");
        assert_eq!(qso.frequency_mhz, Some(144.39));
        assert_eq!(qso.mode, "FM");
    }

    #[test]
    fn skips_records_without_identity_and_reports_it() {
        let input = "<EOH>\n\
            <CALL:5>JA1XX <QSO_DATE:8>20260101 <TIME_ON:6>120000 <BAND:3>20m <EOR>\n\
            <QSO_DATE:8>20260102 <TIME_ON:6>120000 <BAND:3>20m <EOR>\n";
        let imported = import_adi(input).unwrap();
        assert_eq!(imported.qsos.len(), 1);
        assert_eq!(imported.skipped, 1);
        assert!(imported.warnings.iter().any(|w| w.contains("缺少呼号")));
    }

    #[test]
    fn imports_qsl_and_equipment_tags() {
        let input = "<EOH>\n\
            <CALL:5>JA1XX <QSO_DATE:8>20260101 <TIME_ON:6>120000 \
            <BAND:3>20m <MODE:3>SSB <QSL_SENT:1>Y <QSL_RCVD:1>Y \
            <MY_RIG:7>IC-7300 <MY_ANTENNA:6>Dipole <NOTES:3>73! <EOR>\n";
        let imported = import_adi(input).unwrap();
        let qso = &imported.qsos[0];
        assert_eq!(qso.qsl_status, QslStatus::Confirmed);
        assert_eq!(qso.rig, "IC-7300");
        assert_eq!(qso.antenna, "Dipole");
        assert_eq!(qso.notes, "73!");
    }

    #[test]
    fn escapes_unicode_notes_with_a_byte_length() {
        let mut original = sample_qso(0, "BG1ABC");
        original.notes = "从北京发来的问候 73".into();
        let adif = export_adi(&[original]);
        assert!(adif.contains("从北京"));
        let imported = import_adi(&adif).unwrap();
        assert_eq!(imported.qsos[0].notes, "从北京发来的问候 73");
    }

    #[test]
    fn empty_input_is_not_an_import_error() {
        let imported = import_adi("").unwrap();
        assert!(imported.qsos.is_empty());
        assert_eq!(imported.skipped, 0);
    }
}
