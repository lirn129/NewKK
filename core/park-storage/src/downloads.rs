use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
mod queue;
pub use queue::{
    change_queue_batch, change_status, finish_chapter, plan, record_failure, record_progress,
    video_pending, with_chapter, ActiveDownloads, DownloadPlan, DownloadSlot,
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid_download")]
    Invalid,
    #[error("unavailable_download")]
    Unavailable,
    #[error("database")]
    Database(#[from] rusqlite::Error),
}
type Result<T> = std::result::Result<T, Error>;

fn hash(id: &str) -> String {
    format!("{:x}", Sha256::digest(id.as_bytes()))
}

fn clean_filename_part(value: &str, max_bytes: usize) -> String {
    let clean: String = value
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let collapsed = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim_matches([' ', '.']);
    let mut out = String::new();
    for c in trimmed.chars() {
        if out.len() + c.len_utf8() > max_bytes {
            break;
        }
        out.push(c);
    }
    out.trim_matches([' ', '.']).to_owned()
}

/// 生成扁平视频文件名的主体（不含扩展名）：默认使用作品标题，
/// 章节标题与作品标题不同（多集/分集）时追加 ` - 章节标题`。
pub fn flat_video_stem(work_title: &str, chapter_title: &str) -> String {
    let work = clean_filename_part(work_title, 90);
    let chapter = clean_filename_part(chapter_title, 60);
    let work = if work.is_empty() { "video".to_owned() } else { work };
    let stem = if !chapter.is_empty() && chapter != work {
        format!("{work} - {chapter}")
    } else {
        work
    };
    let base = stem.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            base.strip_prefix(prefix)
                .is_some_and(|v| v.chars().count() == 1 && "123456789¹²³".contains(v))
        });
    if reserved {
        format!("_{stem}")
    } else {
        stem
    }
}

/// 在下载根目录为扁平视频选择不冲突的文件名；同名任务或已有文件时追加序号。
pub fn flat_video_name(db: &Connection, base: &Path, stem: &str, ext: &str) -> Result<String> {
    let ext = ext.trim_start_matches('.');
    if ext.is_empty()
        || ext.len() > 12
        || !ext.bytes().all(|b| b.is_ascii_alphanumeric())
        || !base.is_dir()
    {
        return Err(Error::Invalid);
    }
    let mut used = HashSet::new();
    let mut query = db.prepare("SELECT json FROM download_tasks")?;
    let rows = query.query_map([], |row| row.get::<_, String>(0))?;
    for row in rows {
        let raw = row?;
        let Ok(task) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        if let Some(files) = task["flatVideoFiles"].as_object() {
            for value in files.values() {
                if let Some(name) = value.as_str() {
                    used.insert(name.to_owned());
                }
            }
        }
    }
    for index in 1..=10000u32 {
        let suffix = if index == 1 {
            String::new()
        } else {
            format!(" ({index})")
        };
        let candidate = format!("{stem}{suffix}.{ext}");
        if !used.contains(&candidate) && !base.join(&candidate).exists() {
            return Ok(candidate);
        }
    }
    Err(Error::Unavailable)
}

fn prune_empty_dirs(start: &Path, base: &Path) {
    if !start.starts_with(base) {
        return;
    }
    let mut current = start.to_path_buf();
    while current != base && current.starts_with(base) {
        if fs::remove_dir(&current).is_err() {
            break;
        }
        let Some(parent) = current.parent() else { break };
        current = parent.to_path_buf();
    }
}

/// 将旧版嵌套目录中的已完成视频迁移到下载根目录，并使用作品标题命名。
/// `.m3u8` 播放列表需要同目录分片资源，保留原布局。
pub fn migrate_flat_videos(db: &mut Connection) -> Result<u64> {
    let rows: Vec<(String, String, String, String)> = {
        let mut query =
            db.prepare("SELECT uid,source,json,dir FROM download_tasks WHERE json_extract(json,'$.media')='video'")?;
        let mapped = query.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?;
        mapped.collect::<rusqlite::Result<Vec<_>>>()?
    };
    let mut moved = 0u64;
    for (uid, source, raw, dir) in rows {
        let Ok(mut data) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let prefix = format!("{source}:");
        let Some(work) = uid.strip_prefix(&prefix) else {
            continue;
        };
        let entries: Vec<(String, String)> = data["videoFiles"]
            .as_object()
            .map(|files| {
                files
                    .iter()
                    .filter_map(|(id, path)| {
                        path.as_str().map(|p| (id.clone(), p.to_owned()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if entries.is_empty() {
            continue;
        }
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let Ok(work_dir) = owned_directory(&tx, &source, work, Path::new(&dir)) else {
            continue;
        };
        let Some(base) = work_dir.parent().and_then(Path::parent) else {
            continue;
        };
        let work_title = data["item"]["title"].as_str().unwrap_or("").to_owned();
        let chapter_titles: std::collections::HashMap<String, String> = data["chapters"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| {
                Some((
                    c["id"].as_str()?.to_owned(),
                    c["title"].as_str().unwrap_or("").to_owned(),
                ))
            })
            .collect();
        let mut changed = false;
        for (chapter, relative) in entries {
            if data["flatVideoFiles"][chapter.as_str()].as_str().is_some() {
                continue;
            }
            let rel = Path::new(&relative);
            if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
                continue;
            }
            let old_path = work_dir.join(rel);
            let ext = old_path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("");
            if ext.eq_ignore_ascii_case("m3u8") {
                continue;
            }
            let Ok(canonical) = old_path.canonicalize() else {
                continue;
            };
            if !canonical.starts_with(&work_dir) || !canonical.is_file() {
                continue;
            }
            let chapter_title = chapter_titles
                .get(&chapter)
                .map(String::as_str)
                .unwrap_or("");
            let stem = flat_video_stem(&work_title, chapter_title);
            let Ok(name) = flat_video_name(&tx, base, &stem, ext) else {
                continue;
            };
            let target = base.join(&name);
            if fs::rename(&canonical, &target).is_err() {
                continue;
            }
            data["flatVideoFiles"][chapter.as_str()] = Value::from(name);
            if let Some(files) = data["videoFiles"].as_object_mut() {
                files.remove(&chapter);
            }
            changed = true;
            moved += 1;
        }
        if changed {
            tx.execute(
                "UPDATE download_tasks SET json=? WHERE uid=? AND source=?",
                params![data.to_string(), uid, source],
            )?;
        }
        tx.commit()?;
    }
    Ok(moved)
}

/// 调用方持有写事务。重复添加同一章不会清除完成记录或移动原文件。
pub fn enqueue_chapters(
    db: &rusqlite::Transaction<'_>,
    source: &str,
    item: &Value,
    chapters: &[Value],
    default_root: &Path,
    media: &str,
    selection: Option<&Value>,
    now: i64,
) -> Result<()> {
    if chapters.is_empty()
        || !matches!(media, "comic" | "video" | "novel" | "bundle")
        || (media == "bundle" && (chapters.len() != 1 || selection.is_none()))
    {
        return Err(Error::Invalid);
    }
    let work = item["id"].as_str().ok_or(Error::Invalid)?;
    let uid = format!("{source}:{work}");
    let existing: Option<(String, String)> = db
        .query_row(
            "SELECT dir,json FROM download_tasks WHERE uid=?",
            [&uid],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (dir, mut data) = match existing {
        Some((dir, raw)) => {
            let data: Value = serde_json::from_str(&raw).map_err(|_| Error::Invalid)?;
            if data["item"]["source"] != source
                || data["item"]["id"] != work
                || data["media"] != media
                || !data["deletingChapters"].is_null()
            {
                return Err(Error::Invalid);
            }
            (PathBuf::from(dir), data)
        }
        None => {
            if !default_root.is_absolute()
                || default_root.components().any(|c| c == Component::ParentDir)
            {
                return Err(Error::Invalid);
            }
            fs::create_dir_all(default_root).map_err(|_| Error::Unavailable)?;
            let mut record = item.clone();
            record["source"] = source.into();
            (
                default_root.join(hash(source)).join(hash(work)),
                serde_json::json!({
                    "item": record, "media": media, "chapters": [], "completed": [], "status": 0,
                    "done": 0, "total": 0, "bytes": 0
                }),
            )
        }
    };
    let list = data["chapters"].as_array_mut().ok_or(Error::Invalid)?;
    let previous = list.len();
    let mut ids = list
        .iter()
        .map(|v| v["id"].as_str().map(str::to_owned).ok_or(Error::Invalid))
        .collect::<Result<BTreeSet<_>>>()?;
    for chapter in chapters {
        let key = chapter["id"].as_str().ok_or(Error::Invalid)?;
        if ids.insert(key.into()) {
            list.push(chapter.clone());
        }
    }
    let total = list.len();
    if total == previous && data["status"] == 3 {
        return Ok(());
    }
    if media == "bundle" {
        let id = chapters[0]["id"].as_str().ok_or(Error::Invalid)?;
        if data["bundleNodes"].is_null() {
            data["bundleNodes"] = serde_json::json!({});
        }
        let nodes = data["bundleNodes"].as_object_mut().ok_or(Error::Invalid)?;
        nodes.insert(id.to_owned(), selection.cloned().ok_or(Error::Invalid)?);
    } else if let Some(choice) = selection {
        if data["videoSelection"] != *choice {
            data.as_object_mut()
                .ok_or(Error::Invalid)?
                .remove("transfer");
        }
        data["videoQuality"] = choice["quality"].clone();
        data["videoSelection"] = choice.clone();
    }
    let owned = owned_directory(db, source, work, &dir)?;
    if data["status"] != 1 {
        data["status"] = 0.into();
    }
    data["total"] = total.into();
    data["error"] = Value::Null;
    db.execute(
        "INSERT INTO download_tasks(uid,source,json,dir,created_at) VALUES(?,?,?,?,?)
         ON CONFLICT(uid) DO UPDATE SET json=excluded.json",
        params![
            uid,
            source,
            data.to_string(),
            owned.to_str().ok_or(Error::Invalid)?,
            now
        ],
    )?;
    Ok(())
}

/// 基线在每条任务记录内保存所选卷。只在能够确认卷、站点和作品归属后操作文件。
pub fn owned_directory(db: &Connection, source: &str, work: &str, dir: &Path) -> Result<PathBuf> {
    let base = dir.parent().and_then(Path::parent).ok_or(Error::Invalid)?;
    let source_dir = hash(source);
    let work_dir = hash(work);
    if !dir.is_absolute()
        || dir.components().any(|c| c == Component::ParentDir)
        || base.join(&source_dir).join(&work_dir) != dir
    {
        return Err(Error::Invalid);
    }
    let base = base.canonicalize().map_err(|_| Error::Unavailable)?;
    if !base.is_dir() {
        return Err(Error::Unavailable);
    }
    let real = base.join(source_dir).join(work_dir);
    let mut other = db.prepare("SELECT dir FROM download_tasks WHERE uid != ?1")?;
    for path in other.query_map([format!("{source}:{work}")], |r| r.get::<_, String>(0))? {
        let path = PathBuf::from(path?);
        if dir.starts_with(&path) || path.starts_with(dir) {
            return Err(Error::Invalid);
        }
        if let Ok(path) = path.canonicalize() {
            if real.starts_with(&path) || path.starts_with(&real) {
                return Err(Error::Invalid);
            }
        }
    }
    for path in [real.parent().ok_or(Error::Invalid)?, &real] {
        match fs::symlink_metadata(path) {
            Ok(meta) if meta.is_dir() && path.canonicalize().ok().as_deref() == Some(path) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Ok(_) => return Err(Error::Invalid),
            Err(_) => return Err(Error::Unavailable),
        }
    }
    Ok(real)
}

fn task(db: &Connection, uid: &str, source: &str, work: &str) -> Result<(PathBuf, Value)> {
    let (dir, raw) = db
        .query_row(
            "SELECT dir,json FROM download_tasks WHERE uid=? AND source=?",
            params![uid, source],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?
        .ok_or(Error::Unavailable)?;
    let value: Value = serde_json::from_str(&raw).map_err(|_| Error::Invalid)?;
    if value["item"]["source"].as_str() != Some(source)
        || value["item"]["id"].as_str() != Some(work)
    {
        return Err(Error::Invalid);
    }
    Ok((dir.into(), value))
}

/// 只替换仍有该未完分集的现有任务。确认期间删除、完成或进入删除流程时保留原状。
pub fn choose_video_line(
    db: &mut Connection,
    source: &str,
    work: &str,
    episode: &str,
    choice: Value,
) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let uid = format!("{source}:{work}");
    let (_, mut data) = task(&tx, &uid, source, work)?;
    let chapters = data["chapters"].as_array().ok_or(Error::Invalid)?;
    let completed = data["completed"].as_array().ok_or(Error::Invalid)?;
    if data["media"] != "video"
        || !data["deletingChapters"].is_null()
        || !matches!(data["status"].as_i64(), Some(0 | 1 | 2 | 4))
        || !chapters.iter().any(|c| c["id"] == episode)
        || completed.iter().any(|c| c == episode)
        || choice["episode"] != episode
    {
        return Err(Error::Invalid);
    }
    data["videoQuality"] = choice["quality"].clone();
    data.as_object_mut()
        .ok_or(Error::Invalid)?
        .remove("transfer");
    data["videoSelection"] = choice;
    data["error"] = Value::Null;
    if data["status"] != 1 {
        data["status"] = 0.into();
    }
    tx.execute(
        "UPDATE download_tasks SET json=? WHERE uid=? AND source=?",
        params![data.to_string(), uid, source],
    )?;
    tx.commit()?;
    Ok(())
}

fn remove_owned(path: &Path, directory: bool) -> Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(Error::Unavailable),
    };
    if path.canonicalize().ok().as_deref() != Some(path) {
        return Err(Error::Invalid);
    }
    match (directory, meta.is_dir(), meta.is_file()) {
        (true, true, _) => fs::remove_dir_all(path),
        (false, _, true) => fs::remove_file(path),
        _ => return Err(Error::Invalid),
    }
    .map_err(|_| Error::Unavailable)
}

/// 分两次提交。首次提交后即使进程终止，仍可用同一任务重试原范围。
pub fn delete(db: &mut Connection, source: &str, work: &str, requested: &[String]) -> Result<bool> {
    delete_selected(db, source, work, Some(requested), None, None).map(|(whole, _)| whole)
}

/// 详情页确认只对当时显示的任务有效。
pub fn delete_confirmed(
    db: &mut Connection,
    source: &str,
    work: &str,
    created_at: i64,
) -> Result<bool> {
    delete_selected(db, source, work, Some(&[]), Some(created_at), None).map(|(whole, _)| whole)
}

pub fn delete_read(db: &mut Connection) -> Result<u64> {
    let mut query = db.prepare(
        "SELECT DISTINCT c.source,c.work_id FROM chapters c
        JOIN download_tasks d ON d.source=c.source AND d.uid=c.source||':'||c.work_id
        WHERE c.read AND c.source!='local' ORDER BY c.source,c.work_id",
    )?;
    let works = query
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    drop(query);
    let mut count = 0;
    for (source, work) in works {
        count += delete_selected(db, &source, &work, None, None, None)?.1;
    }
    Ok(count)
}

/// 读完后仅清理本次通知的、已下载完成且当前仍已读的章节。
pub fn delete_finished_chapters(
    db: &mut Connection,
    source: &str,
    work: &str,
    chapters: &[String],
) -> Result<u64> {
    if chapters.is_empty() || source == "local" {
        return Ok(0);
    }
    delete_selected(db, source, work, None, None, Some(chapters)).map(|(_, count)| count)
}

fn delete_selected(
    db: &mut Connection,
    source: &str,
    work: &str,
    requested: Option<&[String]>,
    created_at: Option<i64>,
    just_read: Option<&[String]>,
) -> Result<(bool, u64)> {
    let uid = format!("{source}:{work}");
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(expected) = created_at {
        let current: Option<i64> = tx
            .query_row(
                "SELECT created_at FROM download_tasks WHERE uid=? AND source=?",
                params![uid, source],
                |row| row.get(0),
            )
            .optional()?;
        if current != Some(expected) {
            return Err(Error::Unavailable);
        }
    }
    let (_, mut data) = match task(&tx, &uid, source, work) {
        Err(Error::Unavailable) if requested.is_none() => return Ok((false, 0)),
        // A whole-task delete of a record that is already gone counts as success, so
        // retries after a concurrent worker cleanup are idempotent.
        Err(Error::Unavailable) if requested.is_some_and(<[String]>::is_empty) => {
            return Ok((true, 0))
        }
        result => result?,
    };
    let ids: BTreeSet<&str> = data["chapters"]
        .as_array()
        .ok_or(Error::Invalid)?
        .iter()
        .map(|c| c["id"].as_str().ok_or(Error::Invalid))
        .collect::<Result<_>>()?;
    let mut scope: BTreeSet<String> = if let Some(ids) = requested {
        ids.iter().cloned().collect()
    } else {
        if source == "local" || (just_read.is_none() && data["media"] != "comic") {
            return Ok((false, 0));
        }
        let completed: BTreeSet<&str> = data["completed"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let mut query =
            tx.prepare("SELECT chapter_id FROM chapters WHERE source=? AND work_id=? AND read")?;
        let read = query
            .query_map(params![source, work], |row| row.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        read.into_iter()
            .filter(|id| {
                completed.contains(id.as_str())
                    && ids.contains(id.as_str())
                    && just_read.is_none_or(|allowed| allowed.contains(id))
            })
            .collect()
    };
    if requested.is_none() && scope.is_empty() {
        return Ok((false, 0));
    }
    let count = scope.len() as u64;
    let mut whole = scope.is_empty();
    if let Some(pending) = data.get("deletingChapters").filter(|v| !v.is_null()) {
        let pending = pending.as_array().ok_or(Error::Invalid)?;
        if requested.is_none()
            && ((pending.is_empty() && scope.len() != ids.len())
                || pending
                    .iter()
                    .any(|id| !id.as_str().is_some_and(|s| scope.contains(s))))
        {
            return Err(Error::Unavailable);
        }
        whole |= pending.is_empty();
        for id in pending {
            scope.insert(id.as_str().ok_or(Error::Invalid)?.to_owned());
        }
    }
    if scope.iter().any(|id| !ids.contains(id.as_str())) {
        return Err(Error::Invalid);
    }
    if whole || scope.len() == ids.len() {
        scope.clear();
    }
    data["deletingChapters"] = serde_json::json!(scope);
    tx.execute(
        "UPDATE download_tasks SET json=? WHERE uid=?",
        params![data.to_string(), uid],
    )?;
    tx.commit()?;

    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // 重新读取最新待删集合，避免并发请求或另一个进程覆盖后来的章节。
    let (dir, mut data) = match task(&tx, &uid, source, work) {
        Ok(row) => row,
        Err(Error::Unavailable) => return Ok((true, count)),
        Err(e) => return Err(e),
    };
    let Some(pending) = data.get("deletingChapters") else {
        return Ok((false, count));
    };
    let scope: BTreeSet<String> =
        serde_json::from_value(pending.clone()).map_err(|_| Error::Invalid)?;
    if scope.is_empty() {
        // Whole-task deletion must always clear the task record, even when the
        // download directory is missing/moved (e.g. migrated data dirs), the task
        // never started writing files, or an earlier delete was interrupted.
        // File removal stays best-effort and only runs after the path passes the
        // ownership checks; an unavailable base directory simply means nothing to remove.
        if let Ok(root) = owned_directory(&tx, source, work, &dir) {
            let base = root.parent().and_then(Path::parent);
            if data["media"] == "video" {
                if let (Some(base), Some(files)) =
                    (base, data["flatVideoFiles"].as_object())
                {
                    for value in files.values() {
                        if let Some(name) = value.as_str() {
                            let file = Path::new(name);
                            if file.parent() == Some(Path::new(""))
                                && file.components().all(|c| matches!(c, Component::Normal(_)))
                            {
                                let _ = remove_owned(&base.join(file), false);
                            }
                        }
                    }
                }
            }
            let _ = remove_owned(&root, true);
            if let (Some(base), Some(parent)) = (base, root.parent()) {
                if parent.starts_with(base) {
                    let _ = fs::remove_dir(parent);
                }
            }
        }
        tx.execute("DELETE FROM download_tasks WHERE uid=?", [&uid])?;
    } else {
        let root = owned_directory(&tx, source, work, &dir)?;
        let base = root.parent().and_then(Path::parent);
        let video = data["media"] == "video";
        for id in &scope {
            let folder = if video {
                format!("episode_{}", hash(id))
            } else {
                hash(id)
            };
            if video {
                if let Some(value) = data["flatVideoFiles"].get(id) {
                    let name = value.as_str().ok_or(Error::Invalid)?;
                    let file = Path::new(name);
                    if !file.components().all(|c| matches!(c, Component::Normal(_)))
                        || file.parent() != Some(Path::new(""))
                    {
                        return Err(Error::Invalid);
                    }
                    let other_uses =
                        data["flatVideoFiles"].as_object().is_some_and(|files| {
                            files
                                .iter()
                                .any(|(key, v)| !scope.contains(key) && v == name)
                        });
                    if !other_uses {
                        if let Some(base) = base {
                            remove_owned(&base.join(file), false)?;
                        }
                    }
                }
                if let Some(name) = data["videoFiles"].get(id).and_then(Value::as_str) {
                    let file = Path::new(name);
                    if !file.components().all(|c| matches!(c, Component::Normal(_))) {
                        return Err(Error::Invalid);
                    }
                    let other_uses = data["videoFiles"].as_object().is_some_and(|files| {
                        files
                            .iter()
                            .any(|(key, v)| !scope.contains(key) && v == name)
                    });
                    if !other_uses && file.parent() == Some(Path::new("")) {
                        remove_owned(&root.join(file), false)?;
                    } else if !other_uses && file.parent() != Some(Path::new(&folder)) {
                        return Err(Error::Invalid);
                    }
                }
            }
            remove_owned(&root.join(folder), true)?;
        }
        if let Some(base) = base {
            prune_empty_dirs(&root, base);
        }
        data["chapters"]
            .as_array_mut()
            .ok_or(Error::Invalid)?
            .retain(|c| !c["id"].as_str().is_some_and(|id| scope.contains(id)));
        if let Some(completed) = data["completed"].as_array_mut() {
            completed.retain(|c| !c.as_str().is_some_and(|id| scope.contains(id)));
        }
        if data["transfer"]["chapter"]
            .as_str()
            .is_some_and(|id| scope.contains(id))
        {
            data.as_object_mut()
                .ok_or(Error::Invalid)?
                .remove("transfer");
        }
        data["total"] = Value::from(data["chapters"].as_array().map_or(0, Vec::len));
        data["done"] = Value::from(data["completed"].as_array().map_or(0, Vec::len));
        for name in ["videoFiles", "flatVideoFiles", "bundleNodes"] {
            if let Some(map) = data[name].as_object_mut() {
                map.retain(|id, _| !scope.contains(id));
            }
        }
        data.as_object_mut()
            .ok_or(Error::Invalid)?
            .remove("deletingChapters");
        tx.execute(
            "UPDATE download_tasks SET json=? WHERE uid=?",
            params![data.to_string(), uid],
        )?;
    }
    tx.commit()?;
    Ok((scope.is_empty(), count))
}
