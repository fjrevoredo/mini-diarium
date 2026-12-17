use std::path::{Path, PathBuf};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserBackupsDir(pub PathBuf);
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SafetyBackupsDir(pub(crate) PathBuf);
impl SafetyBackupsDir {
    pub fn from_path(path: PathBuf) -> Self {
        Self(path)
    }
}
impl From<&SafetyBackupsDir> for SafetyBackupsDir {
    fn from(dir: &SafetyBackupsDir) -> Self {
        dir.clone()
    }
}

// Only fixture builds accept raw directories at the database-open boundary.
#[cfg(any(test, feature = "test-support"))]
mod fixtures {
    use super::*;
    impl From<&Path> for SafetyBackupsDir {
        fn from(p: &Path) -> Self {
            Self(p.to_owned())
        }
    }
    impl From<PathBuf> for SafetyBackupsDir {
        fn from(p: PathBuf) -> Self {
            Self(p)
        }
    }
    impl From<&PathBuf> for SafetyBackupsDir {
        fn from(p: &PathBuf) -> Self {
            Self(p.clone())
        }
    }
}
impl AsRef<Path> for SafetyBackupsDir {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

pub fn journal_key(id: Option<&str>) -> Result<String, String> {
    let Some(id) = id else {
        return Ok("unregistered".into());
    };
    let device = matches!(id, "unregistered" | "con" | "aux" | "prn" | "nul")
        || matches!(
            id.as_bytes(),
            [b'c', b'o', b'm', b'1'..=b'9'] | [b'l', b'p', b't', b'1'..=b'9']
        );
    if !device
        && (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    {
        return Ok(id.to_owned());
    }
    if id.len() > 99 {
        return Err("Invalid journal identifier".into());
    }
    Ok(format!("x-{}", hex::encode(id)))
}

pub fn safety_backups_dir(app: &Path, id: Option<&str>) -> Result<SafetyBackupsDir, String> {
    Ok(SafetyBackupsDir(app.join("safety").join(journal_key(id)?)))
}

/// Compare both lexical and resolved ancestors so an absent root is reserved too.
pub fn is_safety_location(app: &Path, path: &Path) -> bool {
    let root = app.join("safety");
    let resolved = app
        .canonicalize()
        .unwrap_or_else(|_| app.to_owned())
        .join("safety");
    let target = root.canonicalize().unwrap_or_else(|_| resolved.clone());
    let same = |a: &Path, b: &Path| a == b || a.as_os_str().eq_ignore_ascii_case(b.as_os_str());
    path.ancestors().any(|p| {
        same(p, &root)
            || same(p, &resolved)
            || p.canonicalize()
                .is_ok_and(|q| q.starts_with(&target) || same(&q, &target))
            || p.parent()
                .and_then(|d| d.canonicalize().ok())
                .zip(p.file_name())
                .is_some_and(|(d, n)| same(&d.join(n), &resolved))
    })
}

#[cfg(test)]
mod tests {
    use super::super::{SnapshotTrigger as T, StoreKind as S};
    use super::*;
    #[test]
    fn test_trigger_routes_to_its_store() {
        for t in [T::Lock, T::Unlock, T::Manual] {
            assert_eq!(t.store(), Some(S::User));
        }
        for t in [T::Migration, T::PreRestore, T::destructive("reset")] {
            assert_eq!(t.store(), Some(S::Safety));
        }
        assert_eq!(T::Adopted.store(), None);
    }
    #[test]
    fn test_journal_key_is_a_safe_path_component() {
        for id in [
            "..",
            "a/b",
            "CON",
            "con",
            "aux",
            "com1",
            "lpt9",
            "A",
            "",
            "unregistered",
        ] {
            let key = journal_key(Some(id)).unwrap();
            assert!(key.starts_with("x-"));
            assert_eq!(Path::new(&key).components().count(), 1);
        }
        assert_eq!(journal_key(None).unwrap(), "unregistered");
        assert_eq!(journal_key(Some("abc1")).unwrap(), "abc1");
        assert!(journal_key(Some(&"a".repeat(100))).is_err());
    }
}
