//! Pre-prune volume manifest. Written to app-data before a double-confirmed
//! volume prune so the user can see exactly which volumes were in scope.

use std::fs::File;
use std::path::{Path, PathBuf};

use devvisor_core::types::VolumeInfo;
use devvisor_core::util::now_unix;
use serde::Serialize;

#[derive(Debug, Serialize)]
struct Manifest<'a> {
    captured_at_unix: u64,
    /// Only the metadata is recorded. Volume *data* is not backed up.
    volumes: &'a [VolumeInfo],
}

pub fn write(dir: &Path, volumes: &[VolumeInfo]) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let stamp = now_unix();
    let path = dir.join(format!("volumes-manifest-{stamp}.json"));
    let mut file = File::create(&path)?;
    serde_json::to_writer_pretty(
        &mut file,
        &Manifest {
            captured_at_unix: stamp,
            volumes,
        },
    )
    .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_json_manifest_of_every_volume() {
        let dir = std::env::temp_dir().join(format!("devvisor-volume-manifest-{}", now_unix()));
        let volumes = vec![VolumeInfo {
            name: "demo_db".into(),
            driver: "local".into(),
            mountpoint: "/var/lib/volumes/demo_db".into(),
            created_at: 1,
            used_by: vec!["demo-db-1".into()],
            size_bytes: 42,
        }];
        let path = write(&dir, &volumes).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("demo_db"));
        assert!(text.contains("42"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
