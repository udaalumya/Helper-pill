use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::recent_files::is_ignored_file;

const THIRTY_DAYS: Duration = Duration::from_secs(30 * 86_400);
const LOG_FILE_NAME: &str = "move-log.txt";
pub const REVIEW_FOLDER_NAME: &str = "To review";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TidyReason {
    OldInstaller { age_days: u64 },
    Duplicate { original_name: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TidyCandidate {
    pub path: PathBuf,
    pub name: String,
    pub size_bytes: u64,
    pub reason: TidyReason,
    pub checked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovedFile {
    pub from: PathBuf,
    pub to: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MoveBatch {
    pub moves: Vec<MovedFile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedFileOp {
    pub path: PathBuf,
    pub error: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MoveOutcome {
    pub batch: MoveBatch,
    pub failures: Vec<FailedFileOp>,
    pub log_error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UndoOutcome {
    pub restored: Vec<PathBuf>,
    pub remaining: MoveBatch,
    pub failures: Vec<FailedFileOp>,
}

struct ScannedFile {
    path: PathBuf,
    name: String,
    size_bytes: u64,
    modified: SystemTime,
}

/// Scans `downloads_dir` (top-level files only) for installers older than 30 days
/// and exact duplicates (matched by size first, then BLAKE3 hash).
/// All returned candidates start unticked (`checked == false`).
pub fn scan_downloads_tidy_up(downloads_dir: &Path, now: SystemTime) -> Vec<TidyCandidate> {
    let Ok(entries) = fs::read_dir(downloads_dir) else {
        return Vec::new();
    };

    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if is_ignored_file(&path) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
            continue;
        };
        let modified = meta
            .modified()
            .or_else(|_| meta.created())
            .unwrap_or(SystemTime::UNIX_EPOCH);

        files.push(ScannedFile {
            path,
            name,
            size_bytes: meta.len(),
            modified,
        });
    }

    let mut candidates = Vec::new();
    let mut flagged_paths = HashSet::new();

    // 1. Installers (.exe, .msi) older than 30 days
    for f in &files {
        if is_installer_extension(&f.path) {
            if let Ok(age) = now.duration_since(f.modified) {
                if age >= THIRTY_DAYS {
                    let age_days = age.as_secs() / 86_400;
                    flagged_paths.insert(f.path.clone());
                    candidates.push(TidyCandidate {
                        path: f.path.clone(),
                        name: f.name.clone(),
                        size_bytes: f.size_bytes,
                        reason: TidyReason::OldInstaller { age_days },
                        checked: false,
                    });
                }
            }
        }
    }

    // 2. Exact duplicates: group by size first, then BLAKE3 hash
    let mut by_size: HashMap<u64, Vec<&ScannedFile>> = HashMap::new();
    for f in &files {
        by_size.entry(f.size_bytes).or_default().push(f);
    }

    let mut by_hash: HashMap<(u64, [u8; 32]), Vec<&ScannedFile>> = HashMap::new();
    for (size, group) in by_size {
        if group.len() < 2 {
            continue;
        }
        for f in group {
            if let Ok(hash) = hash_file_blake3(&f.path) {
                by_hash.entry((size, hash)).or_default().push(f);
            }
        }
    }

    for ((_, _), mut group) in by_hash {
        if group.len() < 2 {
            continue;
        }
        // Keep the newest copy; flag older copies as duplicates.
        group.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.name.cmp(&b.name)));
        let original_name = group[0].name.clone();
        for dup in group.into_iter().skip(1) {
            if flagged_paths.contains(&dup.path) {
                continue;
            }
            flagged_paths.insert(dup.path.clone());
            candidates.push(TidyCandidate {
                path: dup.path.clone(),
                name: dup.name.clone(),
                size_bytes: dup.size_bytes,
                reason: TidyReason::Duplicate {
                    original_name: original_name.clone(),
                },
                checked: false,
            });
        }
    }

    candidates.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes).then_with(|| a.name.cmp(&b.name)));
    candidates
}

fn is_installer_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(ext.to_ascii_lowercase().as_str(), "exe" | "msi")
}

fn hash_file_blake3(path: &Path) -> io::Result<[u8; 32]> {
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(*hasher.finalize().as_bytes())
}

/// Returns a non-clashing path in `dest_dir` for `file_name` (e.g. `name (1).ext`).
pub fn unique_dest_path(dest_dir: &Path, file_name: &str) -> PathBuf {
    let initial = dest_dir.join(file_name);
    if !initial.exists() {
        return initial;
    }

    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name);
    let ext = path.extension().and_then(|e| e.to_str());

    let mut counter = 1u32;
    loop {
        let candidate_name = match ext {
            Some(e) if !e.is_empty() => format!("{stem} ({counter}).{e}"),
            _ => format!("{stem} ({counter})"),
        };
        let candidate = dest_dir.join(candidate_name);
        if !candidate.exists() {
            return candidate;
        }
        counter += 1;
    }
}

/// Moves `paths` into `downloads_dir\To review` without overwriting existing files,
/// and appends each move to `downloads_dir\To review\move-log.txt`.
/// Keeps a record of every file actually moved even if a later move or log write fails.
pub fn move_to_review(downloads_dir: &Path, paths: &[PathBuf]) -> MoveOutcome {
    let review_dir = downloads_dir.join(REVIEW_FOLDER_NAME);
    let mut outcome = MoveOutcome::default();

    if let Err(e) = fs::create_dir_all(&review_dir) {
        let msg = e.to_string();
        for src in paths {
            outcome.failures.push(FailedFileOp {
                path: src.clone(),
                error: msg.clone(),
            });
        }
        return outcome;
    }

    for src in paths {
        if !src.is_file() {
            outcome.failures.push(FailedFileOp {
                path: src.clone(),
                error: "file not found".to_string(),
            });
            continue;
        }
        let Some(file_name) = src.file_name().and_then(|n| n.to_str()) else {
            outcome.failures.push(FailedFileOp {
                path: src.clone(),
                error: "invalid file name".to_string(),
            });
            continue;
        };
        let dest = unique_dest_path(&review_dir, file_name);
        match move_file_no_overwrite(src, &dest) {
            Ok(()) => {
                outcome.batch.moves.push(MovedFile {
                    from: src.clone(),
                    to: dest.clone(),
                });
                if let Err(e) = append_move_log(&review_dir, "MOVE", src, &dest) {
                    outcome.log_error.get_or_insert_with(|| e.to_string());
                }
            }
            Err(e) => {
                outcome.failures.push(FailedFileOp {
                    path: src.clone(),
                    error: e.to_string(),
                });
            }
        }
    }

    outcome
}

/// Restores every file in `batch` back to its original location without overwriting
/// if a file with the same name now exists there.
/// Keeps any un-restored entries (including missing files) in `remaining` for retry.
pub fn undo_move_batch(downloads_dir: &Path, batch: &MoveBatch) -> UndoOutcome {
    let review_dir = downloads_dir.join(REVIEW_FOLDER_NAME);
    let mut outcome = UndoOutcome::default();
    let mut remaining_rev = Vec::new();

    for moved in batch.moves.iter().rev() {
        if !moved.to.is_file() {
            outcome.failures.push(FailedFileOp {
                path: moved.to.clone(),
                error: "file missing from To review".to_string(),
            });
            remaining_rev.push(moved.clone());
            continue;
        }
        let target_dir = moved.from.parent().unwrap_or(downloads_dir);
        if let Err(e) = fs::create_dir_all(target_dir) {
            outcome.failures.push(FailedFileOp {
                path: moved.to.clone(),
                error: e.to_string(),
            });
            remaining_rev.push(moved.clone());
            continue;
        }
        let file_name = moved
            .from
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("restored");
        let dest = unique_dest_path(target_dir, file_name);
        match move_file_no_overwrite(&moved.to, &dest) {
            Ok(()) => {
                if review_dir.is_dir() {
                    let _ = append_move_log(&review_dir, "UNDO", &moved.to, &dest);
                }
                outcome.restored.push(dest);
            }
            Err(e) => {
                outcome.failures.push(FailedFileOp {
                    path: moved.to.clone(),
                    error: e.to_string(),
                });
                remaining_rev.push(moved.clone());
            }
        }
    }

    remaining_rev.reverse();
    outcome.remaining.moves = remaining_rev;
    outcome
}

fn move_file_no_overwrite(src: &Path, dest: &Path) -> io::Result<()> {
    if dest.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "destination already exists",
        ));
    }
    match fs::rename(src, dest) {
        Ok(()) => Ok(()),
        Err(_) => {
            fs::copy(src, dest)?;
            fs::remove_file(src)?;
            Ok(())
        }
    }
}

fn append_move_log(review_dir: &Path, action: &str, from: &Path, to: &Path) -> io::Result<()> {
    let log_path = review_dir.join(LOG_FILE_NAME);
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)?;
    let ts = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    writeln!(f, "{ts}\t{action}\t{}\t->\t{}", from.display(), to.display())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::FileTimes;

    fn temp_test_dir(suffix: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "helper_pill_tidy_{}_{}",
            suffix,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn finds_old_installers_and_exact_duplicates_all_unticked() {
        let dir = temp_test_dir("scan");
        let now = SystemTime::now();
        let old_time = now - Duration::from_secs(35 * 86_400);
        let recent_time = now - Duration::from_secs(5 * 86_400);

        let old_exe = dir.join("old_setup.exe");
        let recent_msi = dir.join("recent_setup.msi");
        let dup_a = dir.join("photo.jpg");
        let dup_b = dir.join("photo_copy.jpg");
        let same_size_diff = dir.join("other.jpg");

        fs::write(&old_exe, b"installer-payload").unwrap();
        File::options()
            .write(true)
            .open(&old_exe)
            .unwrap()
            .set_times(FileTimes::new().set_modified(old_time))
            .unwrap();

        fs::write(&recent_msi, b"new-msi").unwrap();
        File::options()
            .write(true)
            .open(&recent_msi)
            .unwrap()
            .set_times(FileTimes::new().set_modified(recent_time))
            .unwrap();

        fs::write(&dup_a, b"SAME_CONTENT_123").unwrap();
        File::options()
            .write(true)
            .open(&dup_a)
            .unwrap()
            .set_times(FileTimes::new().set_modified(recent_time))
            .unwrap();

        fs::write(&dup_b, b"SAME_CONTENT_123").unwrap();
        File::options()
            .write(true)
            .open(&dup_b)
            .unwrap()
            .set_times(FileTimes::new().set_modified(old_time))
            .unwrap();

        // Same byte length as dup_a/dup_b (16 bytes), different content
        fs::write(&same_size_diff, b"DIFF_CONTENT_999").unwrap();

        let results = scan_downloads_tidy_up(&dir, now);
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|c| !c.checked));

        assert!(results
            .iter()
            .any(|c| c.name == "old_setup.exe" && matches!(c.reason, TidyReason::OldInstaller { .. })));
        assert!(results
            .iter()
            .any(|c| c.name == "photo_copy.jpg" && matches!(c.reason, TidyReason::Duplicate { .. })));
        assert!(!results.iter().any(|c| c.name == "recent_setup.msi"));
        assert!(!results.iter().any(|c| c.name == "other.jpg"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn move_and_undo_restore_every_file_without_overwriting_clashes() {
        let dir = temp_test_dir("move_undo");
        let review = dir.join(REVIEW_FOLDER_NAME);
        fs::create_dir_all(&review).unwrap();

        // Pre-existing file in "To review" with the same name -> must not be overwritten!
        fs::write(review.join("setup.exe"), b"existing-in-review").unwrap();

        let src1 = dir.join("setup.exe");
        let src2 = dir.join("dup.zip");
        fs::write(&src1, b"moved-installer").unwrap();
        fs::write(&src2, b"moved-zip").unwrap();

        let move_res = move_to_review(&dir, &[src1.clone(), src2.clone()]);
        assert!(move_res.failures.is_empty());
        assert!(move_res.log_error.is_none());
        let batch = move_res.batch;
        assert_eq!(batch.moves.len(), 2);
        assert!(!src1.exists());
        assert!(!src2.exists());
        assert_eq!(
            fs::read(review.join("setup.exe")).unwrap(),
            b"existing-in-review"
        );
        assert_eq!(
            fs::read(review.join("setup (1).exe")).unwrap(),
            b"moved-installer"
        );
        assert_eq!(fs::read(review.join("dup.zip")).unwrap(), b"moved-zip");

        let log_text = fs::read_to_string(review.join(LOG_FILE_NAME)).unwrap();
        assert!(log_text.contains("MOVE"));
        assert!(log_text.contains("setup (1).exe"));
        assert!(log_text.contains("dup.zip"));

        // Create a clash at original src1 before undo -> undo must not overwrite it!
        fs::write(&src1, b"new-download-same-name").unwrap();

        let undo_res = undo_move_batch(&dir, &batch);
        assert!(undo_res.failures.is_empty());
        assert!(undo_res.remaining.moves.is_empty());
        assert_eq!(undo_res.restored.len(), 2);
        assert_eq!(fs::read(&src1).unwrap(), b"new-download-same-name");
        assert_eq!(
            fs::read(dir.join("setup (1).exe")).unwrap(),
            b"moved-installer"
        );
        assert_eq!(fs::read(&src2).unwrap(), b"moved-zip");
        assert!(!review.join("setup (1).exe").exists());
        assert!(!review.join("dup.zip").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn partial_move_keeps_moved_files_for_undo_and_reports_failures() {
        let dir = temp_test_dir("partial_move");
        fs::create_dir_all(&dir).unwrap();

        let ok1 = dir.join("first.exe");
        let missing = dir.join("missing.exe");
        let ok2 = dir.join("third.msi");
        fs::write(&ok1, b"one").unwrap();
        fs::write(&ok2, b"three").unwrap();

        let move_res = move_to_review(&dir, &[ok1.clone(), missing.clone(), ok2.clone()]);
        assert_eq!(move_res.batch.moves.len(), 2);
        assert_eq!(move_res.failures.len(), 1);
        assert_eq!(move_res.failures[0].path, missing);
        assert!(!ok1.exists());
        assert!(!ok2.exists());

        // Partial move must still be undoable!
        let undo_res = undo_move_batch(&dir, &move_res.batch);
        assert!(undo_res.failures.is_empty());
        assert!(undo_res.remaining.moves.is_empty());
        assert_eq!(undo_res.restored.len(), 2);
        assert_eq!(fs::read(&ok1).unwrap(), b"one");
        assert_eq!(fs::read(&ok2).unwrap(), b"three");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn log_write_failure_does_not_lose_moved_files_for_undo() {
        let dir = temp_test_dir("log_fail");
        let review = dir.join(REVIEW_FOLDER_NAME);
        fs::create_dir_all(&review).unwrap();
        // Make move-log.txt a directory so OpenOptions fails to write the log.
        fs::create_dir_all(review.join(LOG_FILE_NAME)).unwrap();

        let src = dir.join("installer.exe");
        fs::write(&src, b"payload").unwrap();

        let move_res = move_to_review(&dir, &[src.clone()]);
        assert!(move_res.failures.is_empty());
        assert!(move_res.log_error.is_some());
        assert_eq!(move_res.batch.moves.len(), 1);
        assert!(!src.exists());
        assert!(review.join("installer.exe").is_file());

        // Undo must still restore the moved file despite the earlier log failure.
        let undo_res = undo_move_batch(&dir, &move_res.batch);
        assert!(undo_res.failures.is_empty());
        assert!(undo_res.remaining.moves.is_empty());
        assert_eq!(fs::read(&src).unwrap(), b"payload");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn undo_keeps_unrestored_entries_for_retry_and_reports_errors() {
        let dir = temp_test_dir("undo_retry");
        fs::create_dir_all(&dir).unwrap();

        let f1 = dir.join("a.exe");
        let f2 = dir.join("b.exe");
        fs::write(&f1, b"alpha").unwrap();
        fs::write(&f2, b"beta").unwrap();

        let move_res = move_to_review(&dir, &[f1.clone(), f2.clone()]);
        assert_eq!(move_res.batch.moves.len(), 2);

        // Remove f1 from To review temporarily so first undo fails for f1, succeeds for f2.
        let f1_in_review = move_res.batch.moves[0].to.clone();
        let backup = dir.join("temp_backup_a.exe");
        fs::rename(&f1_in_review, &backup).unwrap();

        let undo1 = undo_move_batch(&dir, &move_res.batch);
        assert_eq!(undo1.restored.len(), 1);
        assert_eq!(fs::read(&f2).unwrap(), b"beta");
        assert_eq!(undo1.failures.len(), 1);
        assert_eq!(undo1.failures[0].path, f1_in_review);
        assert_eq!(undo1.remaining.moves.len(), 1);
        assert_eq!(undo1.remaining.moves[0].from, f1);

        // Put the missing file back and retry using remaining.
        fs::rename(&backup, &f1_in_review).unwrap();
        let undo2 = undo_move_batch(&dir, &undo1.remaining);
        assert!(undo2.failures.is_empty());
        assert!(undo2.remaining.moves.is_empty());
        assert_eq!(undo2.restored.len(), 1);
        assert_eq!(fs::read(&f1).unwrap(), b"alpha");

        let _ = fs::remove_dir_all(&dir);
    }
}
