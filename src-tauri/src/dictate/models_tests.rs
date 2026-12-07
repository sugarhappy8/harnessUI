//! The speech model with the bundled catalog and a models folder of the test's own: its
//! download plan, knowing it is on this computer, its files kept safe, and its removal.

use std::path::Path;

use store::{DownloadPatch, Store};

use super::*;
use crate::downloads::DownloadManager;
use crate::studio::test_support::Scratch;

fn entry() -> DictateEntry {
    offered(&Catalog::bundled()).expect("the bundled catalog offers a speech model")
}

/// A small copy of the entry, so files of its sizes can be written in a test.
fn small_entry() -> DictateEntry {
    let mut entry = entry();
    entry.backbone.size = 11;
    entry.mmproj.size = 7;
    entry
}

struct T {
    store: Store,
    models: PathBuf,
    _dir: Scratch,
}

impl T {
    fn new() -> Self {
        let dir = Scratch::new();
        let models = dir.path().join("models");
        std::fs::create_dir_all(&models).unwrap();
        Self {
            store: Store::open_in_memory().unwrap(),
            models,
            _dir: dir,
        }
    }

    /// Writes `entry`'s files at their places, with their sizes.
    fn place(&self, entry: &DictateEntry) -> (PathBuf, PathBuf) {
        let mut paths = Vec::new();
        for part in [&entry.backbone, &entry.mmproj] {
            let path =
                models::download::destination(&self.models, &entry.repo, &part.path).unwrap();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, vec![1_u8; part.size as usize]).unwrap();
            paths.push(path);
        }
        (paths[0].clone(), paths[1].clone())
    }
}

#[test]
fn the_download_is_both_files_pinned_and_adds_no_model() {
    let t = T::new();
    let entry = entry();
    let (meta, files) = plan_download(&entry, &t.models, &[]).unwrap();
    assert!(meta.file_only);
    assert!(meta.model_files.is_empty() && meta.voice.is_none() && meta.catalog_id.is_none());
    assert_eq!(meta.repo, entry.repo);
    assert_eq!(meta.commit, entry.revision);
    assert_eq!(files.len(), 2);
    for ((spec, dest), part) in files.iter().zip([&entry.backbone, &entry.mmproj]) {
        assert_eq!(spec.path, part.path);
        assert_eq!(spec.size, part.size);
        assert_eq!(spec.sha256.as_deref(), Some(part.sha256.as_str()));
        assert_eq!(spec.commit, entry.revision);
        assert!(dest.starts_with(&t.models));
        assert!(dest.ends_with(&part.path));
    }
    assert_eq!(remaining_bytes(&files), entry.total_bytes());
}

#[test]
fn a_file_another_model_uses_with_another_revision_is_never_replaced() {
    let t = T::new();
    let entry = small_entry();
    let (backbone, _) = t.place(&entry);
    let used = [UsedFile {
        path: backbone.display().to_string(),
        sha256: Some("00".repeat(32)),
    }];
    let (_, files) = plan_download(&entry, &t.models, &used).unwrap();
    assert_ne!(files[0].1, backbone, "a file of its own");
    assert!(files[0].1.display().to_string().contains('@'));
}

#[tokio::test]
async fn nothing_is_on_this_computer_until_both_files_are_there_with_their_sizes() {
    let t = T::new();
    let entry = small_entry();
    assert_eq!(
        refresh_installed(&t.store, &t.models, Some(&entry))
            .await
            .unwrap(),
        None
    );
    let (backbone, mmproj) = t.place(&entry);
    std::fs::write(&mmproj, b"short").unwrap();
    assert_eq!(
        refresh_installed(&t.store, &t.models, Some(&entry))
            .await
            .unwrap(),
        None
    );
    std::fs::write(&mmproj, vec![1_u8; 7]).unwrap();
    let found = refresh_installed(&t.store, &t.models, Some(&entry))
        .await
        .unwrap()
        .expect("found at its place");
    assert_eq!(found.catalog_id, entry.id);
    assert_eq!(found.backbone.path, backbone.display().to_string());
    assert_eq!(installed(&t.store).await.unwrap(), Some(found.clone()));
    let files = found.files();
    assert_eq!(files.bytes, 18);
    assert_eq!(files.mmproj, mmproj);

    // Its files count as in use, with their SHA-256.
    let paths = dictate_model_paths(&t.store).await.unwrap();
    assert_eq!(
        paths,
        [backbone.display().to_string(), mmproj.display().to_string()]
    );
    let used = dictate_files_used(&t.store).await.unwrap();
    assert_eq!(
        used[0].sha256.as_deref(),
        Some(entry.backbone.sha256.to_ascii_lowercase().as_str())
    );

    // A file gone: no longer on this computer, and the record is forgotten.
    std::fs::remove_file(&backbone).unwrap();
    assert_eq!(installed(&t.store).await.unwrap(), None);
    assert_eq!(
        refresh_installed(&t.store, &t.models, Some(&entry))
            .await
            .unwrap(),
        None
    );
    assert!(dictate_model_paths(&t.store).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_finished_download_elsewhere_is_found_and_status_tells_its_group() {
    let t = T::new();
    let entry = small_entry();
    let (meta, files) = plan_download(&entry, &t.models, &[]).unwrap();
    let group = DownloadManager::default()
        .record_group(&t.store, &meta, &files)
        .await
        .unwrap();

    let catalog = Catalog::bundled();
    // With the bundled entry's real sizes nothing is there: the download is on its way.
    let status = status(&t.store, &t.models, &catalog).await.unwrap();
    assert!(status.installed.is_none());
    assert_eq!(status.download_group.as_deref(), Some(group.as_str()));
    let offer = status.offer.expect("offered");
    assert_eq!(offer.size_bytes, self::entry().total_bytes());
    assert_eq!(offer.catalog_id, entry.id);

    // The download finishes: its rows completed, its files at their places.
    for row in t.store.list_downloads(Some(group.clone())).await.unwrap() {
        t.store
            .update_download(
                row.id,
                DownloadPatch {
                    status: Some(DownloadStatus::Completed),
                    ..DownloadPatch::default()
                },
            )
            .await
            .unwrap();
    }
    t.place(&entry);
    let found = refresh_installed(&t.store, &t.models, Some(&entry))
        .await
        .unwrap();
    assert!(found.is_some());
    // Finished: no group on its way.
    assert!(
        groups_of(&t.store, &entry)
            .await
            .unwrap()
            .iter()
            .all(|(_, done)| *done)
    );
}

#[tokio::test]
async fn remove_deletes_both_files_the_finished_download_and_the_record() {
    let t = T::new();
    let entry = small_entry();
    let (meta, files) = plan_download(&entry, &t.models, &[]).unwrap();
    let group = DownloadManager::default()
        .record_group(&t.store, &meta, &files)
        .await
        .unwrap();
    for row in t.store.list_downloads(Some(group.clone())).await.unwrap() {
        t.store
            .update_download(
                row.id,
                DownloadPatch {
                    status: Some(DownloadStatus::Completed),
                    ..DownloadPatch::default()
                },
            )
            .await
            .unwrap();
    }
    let (backbone, mmproj) = t.place(&entry);
    refresh_installed(&t.store, &t.models, Some(&entry))
        .await
        .unwrap()
        .unwrap();

    let (engine, _) =
        super::super::engine::tests::engine_with(super::super::engine::tests::no_card());
    // The catalog's entry has other sizes than the small copy: remove with the recorded files.
    remove(&t.store, &t.models, &Catalog::bundled(), &engine)
        .await
        .unwrap();
    assert!(!backbone.exists() && !mmproj.exists());
    assert!(recorded(&t.store).await.unwrap().is_none());
    assert!(dictate_model_paths(&t.store).await.unwrap().is_empty());
}

#[tokio::test]
async fn remove_leaves_a_file_outside_the_models_folder() {
    let t = T::new();
    let outside = t._dir.path().join("outside.gguf");
    std::fs::write(&outside, b"x").unwrap();
    let file = |path: &Path| InstalledFile {
        path: path.display().to_string(),
        size: 1,
        sha256: "ab".repeat(32),
    };
    let model = InstalledModel {
        catalog_id: "x".into(),
        name: "X".into(),
        backbone: file(&outside),
        mmproj: file(&outside),
    };
    t.store.set_setting(INSTALLED_KEY, &model).await.unwrap();
    let (engine, _) =
        super::super::engine::tests::engine_with(super::super::engine::tests::no_card());
    remove(&t.store, &t.models, &Catalog::bundled(), &engine)
        .await
        .unwrap();
    assert!(outside.exists());
    assert!(recorded(&t.store).await.unwrap().is_none());
}
