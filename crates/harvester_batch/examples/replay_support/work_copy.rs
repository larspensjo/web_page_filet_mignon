//! Checks the source and work folders and makes the disposable copy a replay runs in.

use std::fs;
use std::path::{Component, Path, PathBuf};

use super::HarnessOptions;

const COPY_MARKER: &str = ".replay_bench_copy";

pub(super) fn prepare_work_copy(options: &HarnessOptions) -> Result<(PathBuf, PathBuf), String> {
    let source_dir = resolve_existing(&options.source_dir)?;
    if !source_dir.is_dir() {
        return Err(format!(
            "source folder is not a directory: {}",
            source_dir.display()
        ));
    }
    let work_dir = resolve_guard_path(&options.work_dir)?;
    if work_dir.starts_with(&source_dir) || source_dir.starts_with(&work_dir) {
        return Err(format!(
            "work folder overlaps the source folder: source={} work={}",
            source_dir.display(),
            work_dir.display()
        ));
    }

    if options.reuse_copy {
        if !work_dir.is_dir() {
            return Err(format!(
                "--reuse-copy requires an existing work folder: {}",
                work_dir.display()
            ));
        }
        if !work_dir.join(COPY_MARKER).is_file() {
            return Err(format!(
                "--reuse-copy requires a benchmark copy marker in {}",
                work_dir.display()
            ));
        }
    } else {
        if work_dir.exists() {
            return Err(format!(
                "work folder already exists; choose another path or pass --reuse-copy: {}",
                work_dir.display()
            ));
        }
        if let Some(parent) = work_dir.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("create work-folder parent: {error}"))?;
        }
        copy_directory(&source_dir, &work_dir)?;
        fs::write(
            work_dir.join(COPY_MARKER),
            b"Harvester replay benchmark copy\n",
        )
        .map_err(|error| format!("mark benchmark copy {}: {error}", work_dir.display()))?;
    }
    Ok((source_dir, work_dir))
}

fn resolve_existing(path: &Path) -> Result<PathBuf, String> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|error| format!("read current directory: {error}"))?
            .join(path)
    };
    fs::canonicalize(&absolute)
        .map_err(|error| format!("resolve source folder {}: {error}", absolute.display()))
}

fn resolve_guard_path(path: &Path) -> Result<PathBuf, String> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|error| format!("read current directory: {error}"))?
            .join(path)
    };
    let lexical = normalize_path(&absolute);
    if lexical.exists() {
        return fs::canonicalize(&lexical)
            .map_err(|error| format!("resolve work folder {}: {error}", lexical.display()));
    }
    let mut ancestor = lexical.as_path();
    while !ancestor.exists() {
        ancestor = ancestor
            .parent()
            .ok_or_else(|| format!("cannot resolve work folder path {}", lexical.display()))?;
    }
    let canonical_ancestor = fs::canonicalize(ancestor)
        .map_err(|error| format!("resolve work-folder parent {}: {error}", ancestor.display()))?;
    let suffix = lexical
        .strip_prefix(ancestor)
        .map_err(|error| format!("resolve work-folder suffix: {error}"))?;
    Ok(normalize_path(&canonical_ancestor.join(suffix)))
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn copy_directory(source: &Path, destination: &Path) -> Result<(), String> {
    fs::create_dir_all(destination)
        .map_err(|error| format!("create work folder {}: {error}", destination.display()))?;
    for entry in fs::read_dir(source)
        .map_err(|error| format!("list source folder {}: {error}", source.display()))?
    {
        let entry = entry.map_err(|error| format!("read source entry: {error}"))?;
        let from = entry.path();
        let to = destination.join(entry.file_name());
        let file_type = entry
            .file_type()
            .map_err(|error| format!("inspect source entry {}: {error}", from.display()))?;
        if file_type.is_symlink() {
            return Err(format!(
                "source folder contains a symbolic link: {}",
                from.display()
            ));
        } else if file_type.is_dir() {
            copy_directory(&from, &to)?;
        } else if file_type.is_file() {
            fs::copy(&from, &to)
                .map_err(|error| format!("copy {} to {}: {error}", from.display(), to.display()))?;
        }
    }
    Ok(())
}
