use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::{model::Qso, prefs::Theme};

const CURRENT_VERSION: u32 = 1;
const DATA_FILE: &str = "logbook.json";

#[derive(Debug, Serialize, Deserialize)]
struct Persisted {
    #[serde(default = "current_version")]
    version: u32,
    #[serde(default)]
    theme: Theme,
    #[serde(default = "initial_next_id")]
    next_id: u64,
    #[serde(default)]
    qsos: Vec<Qso>,
}

fn current_version() -> u32 {
    CURRENT_VERSION
}

fn initial_next_id() -> u64 {
    1
}

pub struct Store {
    data_dir: PathBuf,
    data_path: PathBuf,
    next_id: u64,
    theme: Theme,
    qsos: Vec<Qso>,
}

impl Store {
    pub fn open_default() -> Result<Self> {
        let data_dir = if let Some(path) = env::var_os("SIMQSO_DATA_DIR") {
            PathBuf::from(path)
        } else {
            ProjectDirs::from("io", "SimQSO", "SimQSO")
                .map(|dirs| dirs.data_dir().to_path_buf())
                .context("无法确定应用数据目录")?
        };
        Self::open_at(data_dir)
    }

    pub fn open_at(data_dir: PathBuf) -> Result<Self> {
        let data_path = data_dir.join(DATA_FILE);
        if !data_path.exists() {
            return Ok(Self {
                data_dir,
                data_path,
                next_id: 1,
                theme: Theme::Dark,
                qsos: Vec::new(),
            });
        }

        let raw = fs::read_to_string(&data_path).with_context(|| {
            format!("无法读取数据文件 {}。请检查文件权限。", data_path.display())
        })?;
        let persisted: Persisted = serde_json::from_str(&raw).with_context(|| {
            format!(
                "数据文件 {} 不是有效的 SimQSO 日志。为保护数据，程序未做任何修改。",
                data_path.display()
            )
        })?;
        if persisted.version > CURRENT_VERSION {
            bail!(
                "数据文件版本为 {}，高于当前程序支持的版本 {}。请升级 SimQSO。",
                persisted.version,
                CURRENT_VERSION
            );
        }

        let highest_id = persisted.qsos.iter().map(|qso| qso.id).max().unwrap_or(0);
        Ok(Self {
            data_dir,
            data_path,
            next_id: persisted.next_id.max(highest_id.saturating_add(1)).max(1),
            theme: persisted.theme,
            qsos: persisted.qsos,
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn data_path(&self) -> &Path {
        &self.data_path
    }

    pub fn theme(&self) -> Theme {
        self.theme
    }

    pub fn qsos(&self) -> &[Qso] {
        &self.qsos
    }

    pub fn set_theme(&mut self, theme: Theme) -> Result<()> {
        if self.theme == theme {
            return Ok(());
        }
        let previous = self.theme;
        self.theme = theme;
        if let Err(error) = self.save() {
            self.theme = previous;
            return Err(error);
        }
        Ok(())
    }

    pub fn add(&mut self, mut qso: Qso) -> Result<u64> {
        let previous_next_id = self.next_id;
        let previous_len = self.qsos.len();
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        qso.id = id;
        self.qsos.push(qso);

        if let Err(error) = self.save() {
            self.qsos.truncate(previous_len);
            self.next_id = previous_next_id;
            return Err(error);
        }
        Ok(id)
    }

    pub fn update(&mut self, qso: Qso) -> Result<()> {
        let Some(index) = self.qsos.iter().position(|saved| saved.id == qso.id) else {
            bail!("要更新的通联记录不存在。");
        };
        let previous = self.qsos[index].clone();
        self.qsos[index] = qso;
        if let Err(error) = self.save() {
            self.qsos[index] = previous;
            return Err(error);
        }
        Ok(())
    }

    pub fn delete(&mut self, id: u64) -> Result<Option<Qso>> {
        let Some(index) = self.qsos.iter().position(|qso| qso.id == id) else {
            return Ok(None);
        };
        let removed = self.qsos.remove(index);
        if let Err(error) = self.save() {
            self.qsos.insert(index, removed);
            return Err(error);
        }
        Ok(Some(removed))
    }

    pub fn import(&mut self, imported: Vec<Qso>) -> Result<usize> {
        if imported.is_empty() {
            return Ok(0);
        }

        let previous_len = self.qsos.len();
        let previous_next_id = self.next_id;
        for mut qso in imported {
            qso.id = self.next_id;
            self.next_id = self.next_id.saturating_add(1);
            self.qsos.push(qso);
        }
        let count = self.qsos.len() - previous_len;

        if let Err(error) = self.save() {
            self.qsos.truncate(previous_len);
            self.next_id = previous_next_id;
            return Err(error);
        }
        Ok(count)
    }

    fn save(&self) -> Result<()> {
        fs::create_dir_all(&self.data_dir)
            .with_context(|| format!("无法创建数据目录 {}", self.data_dir.display()))?;

        let persisted = Persisted {
            version: CURRENT_VERSION,
            theme: self.theme,
            next_id: self.next_id,
            qsos: self.qsos.clone(),
        };
        let mut json = serde_json::to_string_pretty(&persisted).context("无法序列化本地日志")?;
        json.push('\n');

        let temporary_path = self.data_path.with_extension("json.tmp");
        let write_result = (|| -> Result<()> {
            let mut file = fs::File::create(&temporary_path)
                .with_context(|| format!("无法创建临时文件 {}", temporary_path.display()))?;
            file.write_all(json.as_bytes())
                .context("无法写入临时日志文件")?;
            file.sync_all().context("无法同步临时日志文件")?;
            drop(file);

            if self.data_path.exists() {
                let backup_path = self.data_path.with_extension("json.bak");
                fs::copy(&self.data_path, &backup_path)
                    .with_context(|| format!("无法备份日志到 {}", backup_path.display()))?;
            }

            fs::rename(&temporary_path, &self.data_path)
                .with_context(|| format!("无法提交日志文件 {}", self.data_path.display()))?;
            Ok(())
        })();

        if write_result.is_err() {
            let _ = fs::remove_file(&temporary_path);
        }
        write_result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::QsoForm;
    use chrono::{TimeZone, Utc};

    fn qso(callsign: &str) -> Qso {
        let mut form = QsoForm::new(Utc.with_ymd_and_hms(2026, 12, 13, 1, 2, 3).unwrap());
        form.callsign = callsign.into();
        form.band = "40m".into();
        form.mode = "CW".into();
        form.validate(0).unwrap()
    }

    #[test]
    fn persists_add_update_delete_and_theme() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open_at(dir.path().to_path_buf()).unwrap();
        assert!(store.qsos().is_empty());

        let first_id = store.add(qso("JA1XX")).unwrap();
        let second_id = store.add(qso("BG1ABC")).unwrap();
        assert_ne!(first_id, second_id);
        store.set_theme(Theme::Light).unwrap();

        let mut store = Store::open_at(dir.path().to_path_buf()).unwrap();
        assert_eq!(store.qsos().len(), 2);
        assert_eq!(store.theme(), Theme::Light);

        let mut edited = store.qsos()[0].clone();
        edited.notes = "updated".into();
        store.update(edited).unwrap();
        store.delete(second_id).unwrap();

        let store = Store::open_at(dir.path().to_path_buf()).unwrap();
        assert_eq!(store.qsos().len(), 1);
        assert_eq!(store.qsos()[0].notes, "updated");
        assert_eq!(store.theme(), Theme::Light);
        assert!(store.data_path().with_extension("json.bak").exists());
    }

    #[test]
    fn import_assigns_unique_ids() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open_at(dir.path().to_path_buf()).unwrap();
        let count = store
            .import(vec![qso("JA1XX"), qso("BG1ABC"), qso("K1ABC")])
            .unwrap();
        assert_eq!(count, 3);

        let ids: Vec<_> = store.qsos().iter().map(|qso| qso.id).collect();
        assert_eq!(ids.len(), 3);
        assert_ne!(ids[0], ids[1]);
        assert_ne!(ids[1], ids[2]);
    }

    #[test]
    fn repairs_a_too_low_next_id_on_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DATA_FILE);
        fs::write(
            &path,
            r#"{
                "version": 1,
                "theme": "dark",
                "next_id": 1,
                "qsos": [{
                    "id": 41,
                    "utc": "2026-12-13T01:02:03Z",
                    "callsign": "JA1XX",
                    "band": "40m",
                    "frequency_mhz": null,
                    "mode": "CW",
                    "rst_sent": "",
                    "rst_received": "",
                    "power_w": null,
                    "grid_square": "",
                    "qth": "",
                    "rig": "",
                    "antenna": "",
                    "qsl_status": "unsent",
                    "notes": ""
                }]
            }"#,
        )
        .unwrap();

        let mut store = Store::open_at(dir.path().to_path_buf()).unwrap();
        let new_id = store.add(qso("BG1ABC")).unwrap();
        assert!(new_id > 41);
    }

    #[test]
    fn reports_corrupt_data_without_overwriting_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DATA_FILE);
        fs::write(&path, "not json").unwrap();
        assert!(Store::open_at(dir.path().to_path_buf()).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "not json");
    }
}
