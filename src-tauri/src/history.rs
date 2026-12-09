use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

const MAX_UNPINNED_RECORDS: usize = 500;
const HISTORY_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelEntry {
    pub channel_id: String,
    pub provider: String,
    pub model: String,
    pub label: String,
    pub translated_text: String,
    pub ttft_ms: Option<u64>,
    pub total_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryRecord {
    pub id: String,
    pub source_text: String,
    pub target_lang: String,
    pub mode: String,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub pinned: bool,
    pub channels: Vec<ChannelEntry>,
}

fn default_version() -> u32 {
    HISTORY_SCHEMA_VERSION
}

#[derive(Serialize, Deserialize)]
struct HistoryFile {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default)]
    records: Vec<HistoryRecord>,
}

pub fn history_path() -> PathBuf {
    if let Some(dirs) = ProjectDirs::from("ai", "zleo", "gloss") {
        dirs.data_dir().join("history.json")
    } else {
        PathBuf::from("gloss-history.json")
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone)]
pub struct HistoryStore {
    path: PathBuf,
    records: Vec<HistoryRecord>,
}

impl HistoryStore {
    pub fn load_default() -> Self {
        Self::load_from(history_path())
    }

    pub fn load_from(path: PathBuf) -> Self {
        let records = match std::fs::read_to_string(&path) {
            Ok(raw) => serde_json::from_str::<HistoryFile>(&raw)
                .map(|f| f.records)
                .or_else(|_| serde_json::from_str::<Vec<HistoryRecord>>(&raw))
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        Self { path, records }
    }

    pub fn lookup_cache(
        &self,
        source_text: &str,
        target_lang: &str,
        mode: &str,
        provider: &str,
        model: &str,
    ) -> Option<ChannelEntry> {
        let trimmed_source = source_text.trim();
        if trimmed_source.is_empty() {
            return None;
        }
        let target_lang = target_lang.trim();
        let mode = mode.trim();
        let provider = provider.trim();
        let model = model.trim();

        for record in &self.records {
            if record.source_text.trim() == trimmed_source
                && record.target_lang.eq_ignore_ascii_case(target_lang)
                && record.mode.eq_ignore_ascii_case(mode)
            {
                if let Some(entry) = record.channels.iter().find(|c| {
                    c.provider.eq_ignore_ascii_case(provider)
                        && c.model.eq_ignore_ascii_case(model)
                }) {
                    return Some(entry.clone());
                }
            }
        }
        None
    }

    pub fn upsert_result(
        &mut self,
        source_text: &str,
        target_lang: &str,
        mode: &str,
        mut entry: ChannelEntry,
    ) -> Result<HistoryRecord, String> {
        let trimmed_source = source_text.trim();
        if trimmed_source.is_empty() {
            return Err("无法保存空原文的历史记录".to_string());
        }
        let target_lang = target_lang.trim();
        let mode = mode.trim();
        let ts = if entry.updated_at_ms > 0 {
            entry.updated_at_ms
        } else {
            now_ms()
        };
        entry.updated_at_ms = ts;

        let existing_idx = self.records.iter().position(|r| {
            r.source_text.trim() == trimmed_source
                && r.target_lang.eq_ignore_ascii_case(target_lang)
                && r.mode.eq_ignore_ascii_case(mode)
        });

        let mut record = if let Some(idx) = existing_idx {
            let mut rec = self.records.remove(idx);
            rec.updated_at_ms = ts;
            if let Some(slot) = rec.channels.iter_mut().find(|c| {
                c.provider.eq_ignore_ascii_case(&entry.provider)
                    && c.model.eq_ignore_ascii_case(&entry.model)
            }) {
                *slot = entry;
            } else {
                rec.channels.push(entry);
            }
            rec
        } else {
            HistoryRecord {
                id: uuid::Uuid::new_v4().to_string(),
                source_text: trimmed_source.to_string(),
                target_lang: target_lang.to_string(),
                mode: mode.to_string(),
                created_at_ms: ts,
                updated_at_ms: ts,
                pinned: false,
                channels: vec![entry],
            }
        };

        // Keep updated record at the front (most recent first)
        if record.updated_at_ms == 0 {
            record.updated_at_ms = now_ms();
        }
        let result = record.clone();
        self.records.insert(0, record);
        self.trim_unpinned_limit();
        self.persist()?;
        Ok(result)
    }

    pub fn list(&self, query: Option<&str>, limit: usize) -> Vec<HistoryRecord> {
        let normalized_query = query
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(str::to_lowercase);

        let mut matched: Vec<HistoryRecord> = self
            .records
            .iter()
            .filter(|rec| match normalized_query.as_deref() {
                None => true,
                Some(q) => {
                    rec.source_text.to_lowercase().contains(q)
                        || rec
                            .channels
                            .iter()
                            .any(|c| c.translated_text.to_lowercase().contains(q))
                }
            })
            .cloned()
            .collect();

        matched.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| b.updated_at_ms.cmp(&a.updated_at_ms))
        });

        if matched.len() > limit {
            matched.truncate(limit);
        }
        matched
    }

    pub fn toggle_pin(&mut self, id: &str) -> Result<Option<HistoryRecord>, String> {
        let Some(rec) = self.records.iter_mut().find(|r| r.id == id) else {
            return Ok(None);
        };
        rec.pinned = !rec.pinned;
        let updated = rec.clone();
        self.persist()?;
        Ok(Some(updated))
    }

    pub fn delete(&mut self, id: &str) -> Result<bool, String> {
        let before = self.records.len();
        self.records.retain(|r| r.id != id);
        if self.records.len() != before {
            self.persist()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub fn clear(&mut self, keep_pinned: bool) -> Result<(), String> {
        if keep_pinned {
            self.records.retain(|r| r.pinned);
        } else {
            self.records.clear();
        }
        self.persist()
    }

    fn trim_unpinned_limit(&mut self) {
        let mut unpinned_seen: usize = 0;
        self.records.retain(|rec| {
            if rec.pinned {
                true
            } else {
                unpinned_seen += 1;
                unpinned_seen <= MAX_UNPINNED_RECORDS
            }
        });
    }

    fn persist(&self) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("创建历史数据目录失败: {e}"))?;
            }
        }

        let payload = HistoryFile {
            version: HISTORY_SCHEMA_VERSION,
            records: self.records.clone(),
        };
        let json = serde_json::to_string_pretty(&payload)
            .map_err(|e| format!("序列化历史记录失败: {e}"))?;

        let tmp_name = format!(
            "{}.tmp.{}",
            self.path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("history.json"),
            uuid::Uuid::new_v4()
        );
        let tmp_path = self.path.with_file_name(tmp_name);

        std::fs::write(&tmp_path, &json).map_err(|e| format!("写入历史临时文件失败: {e}"))?;

        if std::fs::rename(&tmp_path, &self.path).is_err() {
            let write_res = std::fs::write(&self.path, &json);
            let _ = std::fs::remove_file(&tmp_path);
            write_res.map_err(|e| format!("写入历史文件失败: {e}"))?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_history_file() -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("gloss_hist_test_{}", uuid::Uuid::new_v4()));
        let file = dir.join("history.json");
        (dir, file)
    }

    fn sample_entry(
        channel_id: &str,
        provider: &str,
        model: &str,
        label: &str,
        translated: &str,
        ts: u64,
    ) -> ChannelEntry {
        ChannelEntry {
            channel_id: channel_id.to_string(),
            provider: provider.to_string(),
            model: model.to_string(),
            label: label.to_string(),
            translated_text: translated.to_string(),
            ttft_ms: Some(120),
            total_ms: 280,
            updated_at_ms: ts,
        }
    }

    #[test]
    fn cache_lookup_and_multichannel_merge_persist_across_reloads() {
        let (dir, file) = temp_history_file();
        let mut store = HistoryStore::load_from(file.clone());

        let r1 = store
            .upsert_result(
                "  ephemeral  ",
                "zh-CN",
                "translate",
                sample_entry(
                    "anthropic:claude-haiku-5-5",
                    "anthropic",
                    "claude-haiku-5-5",
                    "Haiku 5.5",
                    "短暂的",
                    1000,
                ),
            )
            .expect("first upsert");
        assert_eq!(r1.channels.len(), 1);

        let r2 = store
            .upsert_result(
                "ephemeral",
                "zh-CN",
                "translate",
                sample_entry(
                    "google_web:google-web",
                    "google_web",
                    "google-web",
                    "Google 翻译",
                    "转瞬即逝的",
                    1100,
                ),
            )
            .expect("second channel merges into same record");
        assert_eq!(r1.id, r2.id);
        assert_eq!(r2.channels.len(), 2);
        assert_eq!(r2.updated_at_ms, 1100);

        // Updating an existing channel replaces it rather than duplicating
        let r3 = store
            .upsert_result(
                "ephemeral",
                "zh-CN",
                "translate",
                sample_entry(
                    "anthropic:claude-haiku-5-5",
                    "anthropic",
                    "claude-haiku-5-5",
                    "Haiku 5.5",
                    "短暂的；朝生暮死的",
                    1200,
                ),
            )
            .expect("update existing channel");
        assert_eq!(r3.channels.len(), 2);

        // Reload from disk and verify cache lookup
        let reloaded = HistoryStore::load_from(file);
        let hit = reloaded
            .lookup_cache(
                " ephemeral ",
                "zh-CN",
                "translate",
                "anthropic",
                "claude-haiku-5-5",
            )
            .expect("should hit Haiku cache");
        assert_eq!(hit.translated_text, "短暂的；朝生暮死的");

        let g_hit = reloaded
            .lookup_cache("ephemeral", "zh-CN", "translate", "google_web", "google-web")
            .expect("should hit Google Web cache");
        assert_eq!(g_hit.translated_text, "转瞬即逝的");

        // Different mode or target_lang should miss
        assert!(reloaded
            .lookup_cache("ephemeral", "ja", "translate", "anthropic", "claude-haiku-5-5")
            .is_none());
        assert!(reloaded
            .lookup_cache("ephemeral", "zh-CN", "lookup", "anthropic", "claude-haiku-5-5")
            .is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn search_pin_delete_and_clear_work_correctly() {
        let (dir, file) = temp_history_file();
        let mut store = HistoryStore::load_from(file);

        let a = store
            .upsert_result(
                "Rust Ownership",
                "zh-CN",
                "translate",
                sample_entry(
                    "anthropic:claude-haiku-5-5",
                    "anthropic",
                    "claude-haiku-5-5",
                    "Haiku 5.5",
                    "Rust 所有权",
                    1000,
                ),
            )
            .unwrap();
        let b = store
            .upsert_result(
                "Serendipity",
                "zh-CN",
                "translate",
                sample_entry(
                    "google_web:google-web",
                    "google_web",
                    "google-web",
                    "Google 翻译",
                    "意外发现珍宝的运气",
                    2000,
                ),
            )
            .unwrap();

        // Pin older record `a`; list should put pinned first
        let pinned = store.toggle_pin(&a.id).unwrap().expect("record exists");
        assert!(pinned.pinned);

        let all = store.list(None, 50);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, a.id);
        assert_eq!(all[1].id, b.id);

        // Case-insensitive search across source and translations
        let by_source = store.list(Some("ownership"), 50);
        assert_eq!(by_source.len(), 1);
        assert_eq!(by_source[0].id, a.id);

        let by_trans = store.list(Some("珍宝"), 50);
        assert_eq!(by_trans.len(), 1);
        assert_eq!(by_trans[0].id, b.id);

        // Clear unpinned keeps pinned `a`
        store.clear(true).unwrap();
        let after_keep_pinned = store.list(None, 50);
        assert_eq!(after_keep_pinned.len(), 1);
        assert_eq!(after_keep_pinned[0].id, a.id);

        // Delete remaining item
        assert!(store.delete(&a.id).unwrap());
        assert!(!store.delete(&a.id).unwrap());
        assert!(store.list(None, 50).is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn enforces_500_unpinned_limit_without_evicting_pinned() {
        let (dir, file) = temp_history_file();
        let mut store = HistoryStore::load_from(file);

        let pinned_rec = store
            .upsert_result(
                "keep-me-forever",
                "zh-CN",
                "translate",
                sample_entry(
                    "google_web:google-web",
                    "google_web",
                    "google-web",
                    "Google 翻译",
                    "永久保留",
                    1,
                ),
            )
            .unwrap();
        store.toggle_pin(&pinned_rec.id).unwrap();

        // Insert 505 unpinned records
        for i in 0..505u64 {
            store
                .upsert_result(
                    &format!("item-{i}"),
                    "zh-CN",
                    "translate",
                    sample_entry(
                        "google_web:google-web",
                        "google_web",
                        "google-web",
                        "Google 翻译",
                        &format!("译文-{i}"),
                        100 + i,
                    ),
                )
                .unwrap();
        }

        let listed = store.list(None, 600);
        assert_eq!(listed.len(), 501);
        assert_eq!(listed[0].id, pinned_rec.id);
        assert!(listed[0].pinned);
        // Oldest 5 unpinned items (0..5) should have been evicted; item-5..item-504 remain
        assert!(store
            .lookup_cache("item-0", "zh-CN", "translate", "google_web", "google-web")
            .is_none());
        assert!(store
            .lookup_cache("item-504", "zh-CN", "translate", "google_web", "google-web")
            .is_some());
        assert!(store
            .lookup_cache(
                "keep-me-forever",
                "zh-CN",
                "translate",
                "google_web",
                "google-web"
            )
            .is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
