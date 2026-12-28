use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Which known folder a recent file came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderSource {
    Downloads,
    Desktop,
    Screenshots,
}

impl FolderSource {
    pub fn label(self) -> &'static str {
        match self {
            FolderSource::Downloads => "Downloads",
            FolderSource::Desktop => "Desktop",
            FolderSource::Screenshots => "Screenshots",
        }
    }
}

/// Metadata for a recently modified/created file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentFile {
    pub name: String,
    pub path: PathBuf,
    pub source: FolderSource,
    pub modified: SystemTime,
    pub size_bytes: u64,
}

/// Returns true for unfinished browser/tool downloads, OS metadata, and Office lock files.
pub fn is_ignored_file(path: &Path) -> bool {
    let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
        return true;
    };
    let lower_name = file_name.to_ascii_lowercase();

    if lower_name == "desktop.ini"
        || lower_name == "thumbs.db"
        || lower_name == ".ds_store"
        || lower_name.starts_with("~$")
    {
        return true;
    }

    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "crdownload" | "part" | "partial" | "tmp" | "temp" | "download" | "opdownload"
    )
}

/// Scans the top-level files of each folder and returns up to `max_items` newest files.
pub fn scan_recent_files(roots: &[(FolderSource, PathBuf)], max_items: usize) -> Vec<RecentFile> {
    if max_items == 0 {
        return Vec::new();
    }

    let mut items = Vec::new();
    for (source, dir) in roots {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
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
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let modified = meta
                .modified()
                .or_else(|_| meta.created())
                .unwrap_or(SystemTime::UNIX_EPOCH);

            items.push(RecentFile {
                name: name.to_string(),
                path,
                source: *source,
                modified,
                size_bytes: meta.len(),
            });
        }
    }

    items.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.name.cmp(&b.name)));
    items.truncate(max_items);
    items
}

/// Returns all non-ignored top-level file paths currently in `downloads_dir`.
pub fn scan_download_paths(downloads_dir: &Path) -> HashSet<PathBuf> {
    let mut set = HashSet::new();
    let Ok(entries) = fs::read_dir(downloads_dir) else {
        return set;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if is_ignored_file(&path) {
            continue;
        }
        if entry.metadata().is_ok_and(|m| m.is_file()) {
            set.insert(path);
        }
    }
    set
}

/// Checks `current_recent` against the full set of previously seen Downloads paths.
/// Returns the newest genuinely new file from `Downloads` (ignoring files that merely
/// slid into the top-N recent list when a newer file was deleted or moved), and updates
/// `seen_downloads` with all paths in `current_all_downloads`.
pub fn detect_new_download(
    seen_downloads: &mut HashSet<PathBuf>,
    current_recent: &[RecentFile],
    current_all_downloads: &HashSet<PathBuf>,
) -> Option<RecentFile> {
    let new_item = current_recent
        .iter()
        .find(|f| f.source == FolderSource::Downloads && !seen_downloads.contains(&f.path))
        .cloned();
    seen_downloads.retain(|p| current_all_downloads.contains(p));
    for p in current_all_downloads {
        seen_downloads.insert(p.clone());
    }
    new_item
}

pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;

    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.0} KB", b / KB)
    } else if b < GB {
        format!("{:.1} MB", b / MB)
    } else {
        format!("{:.2} GB", b / GB)
    }
}

pub fn format_relative_age(now: SystemTime, modified: SystemTime) -> String {
    let Ok(elapsed) = now.duration_since(modified) else {
        return "just now".to_string();
    };
    let secs = elapsed.as_secs();
    if secs < 10 {
        "just now".to_string()
    } else if secs < 60 {
        format!("{secs}s ago")
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else if secs < 86_400 {
        format!("{}h ago", secs / 3600)
    } else {
        format!("{}d ago", secs / 86_400)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn ignored_files_filter_unfinished_downloads_and_metadata() {
        assert!(is_ignored_file(Path::new("setup.exe.crdownload")));
        assert!(is_ignored_file(Path::new("archive.zip.part")));
        assert!(is_ignored_file(Path::new("video.mp4.partial")));
        assert!(is_ignored_file(Path::new("temp_file.TMP")));
        assert!(is_ignored_file(Path::new("file.opdownload")));
        assert!(is_ignored_file(Path::new("desktop.ini")));
        assert!(is_ignored_file(Path::new("~$Report.docx")));

        assert!(!is_ignored_file(Path::new("invoice.pdf")));
        assert!(!is_ignored_file(Path::new("Screenshot 2026-12-26.png")));
        assert!(!is_ignored_file(Path::new("README")));
    }

    #[test]
    fn scan_recent_files_sorts_newest_first_and_ignores_unfinished() {
        let base = std::env::temp_dir().join(format!(
            "helper_pill_recent_test_{}",
            std::process::id()
        ));
        let dl = base.join("Downloads");
        let desk = base.join("Desktop");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&dl).unwrap();
        fs::create_dir_all(&desk).unwrap();

        let older = dl.join("older.txt");
        let unfinished = dl.join("unfinished.zip.crdownload");
        let newer = desk.join("newer.png");

        fs::write(&older, b"old").unwrap();
        std::thread::sleep(Duration::from_millis(25));
        fs::write(&unfinished, b"partial").unwrap();
        std::thread::sleep(Duration::from_millis(25));
        fs::write(&newer, b"new-image").unwrap();

        let roots = vec![
            (FolderSource::Downloads, dl),
            (FolderSource::Desktop, desk),
        ];
        let found = scan_recent_files(&roots, 5);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "newer.png");
        assert_eq!(found[0].source, FolderSource::Desktop);
        assert_eq!(found[1].name, "older.txt");
        assert_eq!(found[1].source, FolderSource::Downloads);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn formats_sizes_and_ages() {
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(2048), "2 KB");
        assert_eq!(format_size(5 * 1024 * 1024), "5.0 MB");

        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(10_000);
        assert_eq!(
            format_relative_age(now, now - Duration::from_secs(5)),
            "just now"
        );
        assert_eq!(
            format_relative_age(now, now - Duration::from_secs(42)),
            "42s ago"
        );
        assert_eq!(
            format_relative_age(now, now - Duration::from_secs(180)),
            "3m ago"
        );
    }

    #[test]
    fn detect_new_download_ignores_files_that_slide_into_list() {
        let dir = PathBuf::from(r"C:\Users\Test\Downloads");
        let f1 = dir.join("newest.zip");
        let f2 = dir.join("second.pdf");
        let f3 = dir.join("older_slid_in.png");
        let f4 = dir.join("brand_new.msi");

        // All 3 files already existed on disk, even though only f1 & f2 fit in the top-2 recent list.
        let mut seen: HashSet<PathBuf> = [f1.clone(), f2.clone(), f3.clone()].into_iter().collect();
        let now = SystemTime::now();

        // Simulate deleting f1 so f3 slides into the visible recent list.
        let after_delete_recent = vec![
            RecentFile {
                name: "second.pdf".into(),
                path: f2.clone(),
                source: FolderSource::Downloads,
                modified: now,
                size_bytes: 100,
            },
            RecentFile {
                name: "older_slid_in.png".into(),
                path: f3.clone(),
                source: FolderSource::Downloads,
                modified: now,
                size_bytes: 100,
            },
        ];
        let after_delete_all: HashSet<PathBuf> = [f2.clone(), f3.clone()].into_iter().collect();
        assert!(detect_new_download(&mut seen, &after_delete_recent, &after_delete_all).is_none());

        // Now a genuinely new download f4 arrives.
        let after_new_recent = vec![RecentFile {
            name: "brand_new.msi".into(),
            path: f4.clone(),
            source: FolderSource::Downloads,
            modified: now,
            size_bytes: 500,
        }];
        let after_new_all: HashSet<PathBuf> =
            [f2.clone(), f3.clone(), f4.clone()].into_iter().collect();
        let detected = detect_new_download(&mut seen, &after_new_recent, &after_new_all).unwrap();
        assert_eq!(detected.path, f4);

        // Next watcher event for the same file must not re-fire.
        assert!(detect_new_download(&mut seen, &after_new_recent, &after_new_all).is_none());
    }
}
