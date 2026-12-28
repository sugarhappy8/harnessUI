//! Unit tests for the download manager, disk checks, resume, and group metadata.

use super::*;

/// A group saved before 0.0.6 still reads, and a finished download saves its catalog
/// id, its file's path in the repository and the uploader's facts with the model.
#[test]
fn group_meta_old_and_new() {
    let old: GroupMeta = serde_json::from_value(serde_json::json!({
        "repo": "example-quants/Sample-7B-GGUF",
        "commit": "4444444444444444444444444444444444444444",
        "label": "Q4_K_M",
        "modelFiles": ["Q4/Sample-7B-Q4_K_M-00001-of-00002.gguf", "Q4/Sample-7B-Q4_K_M-00002-of-00002.gguf"],
        "projector": null,
        "catalogId": "sample-7b-q4km"
    }))
    .unwrap();
    assert!(old.hub.is_none() && old.parameters.is_none());
    let saved = saved_facts(&old);
    assert_eq!(saved.catalog_id.as_deref(), Some("sample-7b-q4km"));
    assert_eq!(
        saved.repo_file.as_deref(),
        Some("Q4/Sample-7B-Q4_K_M-00001-of-00002.gguf")
    );
    assert!(saved.hub.is_none());
    // Written again, the unknown facts stay out of the JSON.
    let json = serde_json::to_value(&old).unwrap();
    assert!(json.get("hub").is_none() && json.get("parameters").is_none());

    let hub = crate::dto::HubFacts {
        repo: "example-quants/Sample-7B-GGUF".into(),
        author: Some("example-quants".into()),
        pipeline_tag: Some("text-generation".into()),
        base_model: Some("example-labs/Sample-7B".into()),
        languages: vec!["en".into()],
        license: None,
        tags: vec!["code".into()],
        downloads: Some(1),
        likes: Some(2),
        last_modified: None,
        gated: false,
        card_url: "https://huggingface.co/example-quants/Sample-7B-GGUF".into(),
    };
    let new = GroupMeta {
        hub: Some(hub.clone()),
        parameters: Some(7_000_000_000),
        ..old
    };
    let back: GroupMeta = serde_json::from_value(serde_json::to_value(&new).unwrap()).unwrap();
    let saved = saved_facts(&back);
    assert_eq!(saved.hub, Some(hub));
    assert_eq!(saved.parameters, Some(7_000_000_000));

    // Saved uploader facts this version cannot read (a field missing) are dropped on
    // their own: the group still reads, so it can still resume and be registered.
    let mut json = serde_json::to_value(&new).unwrap();
    json["hub"].as_object_mut().unwrap().remove("cardUrl");
    let partial: GroupMeta = serde_json::from_value(json).unwrap();
    assert!(partial.hub.is_none());
    assert_eq!(partial.catalog_id.as_deref(), Some("sample-7b-q4km"));
    assert_eq!(partial.parameters, Some(7_000_000_000));
    assert_eq!(partial.model_files.len(), 2);
}

/// 0.0.7 (P2): a group that is only an installed model's image file names that model; a
/// group saved before (or any model download) has none, and the field stays out of its
/// JSON.
#[test]
fn an_image_file_group_names_its_model() {
    let old: GroupMeta = serde_json::from_value(serde_json::json!({
        "repo": "example-quants/Sample-7B-GGUF",
        "commit": "4444444444444444444444444444444444444444",
        "label": "Q4_K_M",
        "modelFiles": ["Sample-7B-Q4_K_M.gguf"],
        "projector": "mmproj-Sample-F16.gguf",
        "catalogId": null
    }))
    .unwrap();
    assert_eq!(old.image_file_for, None);
    assert!(
        serde_json::to_value(&old)
            .unwrap()
            .get("imageFileFor")
            .is_none()
    );
    let image = GroupMeta {
        label: "Image file".into(),
        model_files: Vec::new(),
        image_file_for: Some("/models/example-quants/Sample-7B-GGUF/Sample-7B-Q4_K_M.gguf".into()),
        ..old
    };
    let json = serde_json::to_value(&image).unwrap();
    assert_eq!(
        json["imageFileFor"],
        "/models/example-quants/Sample-7B-GGUF/Sample-7B-Q4_K_M.gguf"
    );
    let back: GroupMeta = serde_json::from_value(json).unwrap();
    assert_eq!(back.image_file_for, image.image_file_for);
    assert_eq!(back.projector.as_deref(), Some("mmproj-Sample-F16.gguf"));
    assert!(back.model_files.is_empty());
}

/// 0.0.7 (P2 review M2): the repository's image files go with a model download to its
/// row; a group saved before has none and leaves them out of its JSON.
#[test]
fn a_download_carries_its_repositorys_image_files() {
    let old: GroupMeta = serde_json::from_value(serde_json::json!({
        "repo": "example-quants/Sample-7B-GGUF",
        "commit": "4444444444444444444444444444444444444444",
        "label": "Q4_K_M",
        "modelFiles": ["Sample-7B-Q4_K_M.gguf"],
        "projector": null,
        "catalogId": null
    }))
    .unwrap();
    assert_eq!(old.image_files, None);
    assert_eq!(saved_facts(&old).image_files, None);
    assert!(
        serde_json::to_value(&old)
            .unwrap()
            .get("imageFiles")
            .is_none()
    );
    let files = vec![models::RepoFile {
        path: "mmproj-Sample-F16.gguf".into(),
        size: 851_443_712,
        sha256: Some("ab".repeat(32)),
    }];
    let new = GroupMeta {
        image_files: Some(files.clone()),
        ..old
    };
    let back: GroupMeta = serde_json::from_value(serde_json::to_value(&new).unwrap()).unwrap();
    assert_eq!(back.image_files, Some(files.clone()));
    assert_eq!(saved_facts(&back).image_files, Some(files));
    assert_eq!(saved_facts(&back).projector_sha256, None);
}

// ---- 0.0.7 (P6) bug fixes ------------------------------------------------------------

use DownloadStatus as S;

/// A folder of its own for one test, removed when it is dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("downloads-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A row of group `group` for the file at `dest`.
fn row(group: &str, dest: &Path, size: u64, status: DownloadStatus) -> store::Download {
    store::Download {
        id: store::DownloadId(1),
        group_id: group.into(),
        repo: "example-quants/Sample-7B-GGUF".into(),
        file: dest
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        url: String::new(),
        dest_path: dest.display().to_string(),
        size_bytes: size,
        sha256: String::new(),
        bytes_done: 0,
        status,
        etag: None,
        error: None,
        created_at: 0,
        updated_at: 0,
    }
}

/// A model on the Installed list at `path`, with the image file `projector` recorded.
fn installed(path: &Path, projector: Option<&Path>) -> store::ModelRecord {
    store::ModelRecord {
        id: store::ModelId(1),
        path: path.display().to_string(),
        repo: Some("example-quants/Sample-7B-GGUF".into()),
        file_name: String::new(),
        size_bytes: 1,
        sha256: None,
        gguf_summary: serde_json::json!({
            "architecture": "sample",
            "projector": projector.map(|p| p.display().to_string()),
        }),
        added_at: 0,
        source: ModelSource::Download,
    }
}

/// Records the file at `dest` (`size` bytes) in group `group` of `store`, with `status`.
async fn recorded(
    store: &store::Store,
    group: &str,
    dest: &Path,
    size: u64,
    status: DownloadStatus,
) {
    let id = store
        .insert_download(NewDownload {
            group_id: group.into(),
            repo: "example-quants/Sample-7B-GGUF".into(),
            file: dest.file_name().unwrap().to_string_lossy().into_owned(),
            url: String::new(),
            dest_path: dest.display().to_string(),
            size_bytes: size,
            sha256: String::new(),
        })
        .await
        .unwrap();
    let error = (status == S::Failed).then(|| "{}".to_string());
    store
        .update_download(
            id,
            DownloadPatch {
                status: Some(status),
                error: Some(error),
                ..Default::default()
            },
        )
        .await
        .unwrap();
}

async fn statuses(store: &store::Store, group: &str) -> Vec<DownloadStatus> {
    store
        .list_downloads(Some(group.into()))
        .await
        .unwrap()
        .iter()
        .map(|r| r.status)
        .collect()
}

/// A file is whole when it has its full size at its final name.
#[test]
fn a_whole_file_has_its_full_size() {
    let dir = Scratch::new();
    let file = dir.path().join("Sample-7B-Q8_0.gguf");
    assert!(!file_whole(&file, 100), "not there");
    std::fs::write(&file, vec![0u8; 100]).unwrap();
    assert!(file_whole(&file, 100));
    assert!(!file_whole(&file, 101), "another size");
    assert!(!file_whole(dir.path(), 0), "a folder");
}

/// The bug: a vision model whose model file finished and whose image file failed. Resume
/// set every row that was not done back to Queued, so the model file (12.7 GB in the
/// owner's case) was downloaded again from zero, over the good file. Now a finished file
/// waits for the last step and only the image file is downloaded again.
#[tokio::test]
async fn resume_never_downloads_a_finished_file_again() {
    let dir = Scratch::new();
    let model = dir.path().join("Sample-7B-Q8_0.gguf");
    let image = dir.path().join("mmproj-Sample-F16.gguf");
    std::fs::write(&model, vec![0u8; 100]).unwrap();
    let store = store::Store::open_in_memory().unwrap();
    recorded(&store, "g", &model, 100, S::Verifying).await;
    recorded(&store, "g", &image, 50, S::Failed).await;
    requeue(&store, "g").await.unwrap();
    assert_eq!(statuses(&store, "g").await, vec![S::Verifying, S::Queued]);
    let rows = store.list_downloads(Some("g".into())).await.unwrap();
    assert!(rows.iter().all(|r| r.error.is_none()), "errors cleared");
    // The group's task then skips the finished file and downloads the other one.
    assert!(file_done(&rows[0], file_whole(&model, 100)));
    assert!(!file_done(&rows[1], file_whole(&image, 50)));

    // A finished file that is gone since is downloaded again.
    std::fs::remove_file(&model).unwrap();
    requeue(&store, "g").await.unwrap();
    assert_eq!(statuses(&store, "g").await, vec![S::Queued, S::Queued]);

    // Every row: what Resume makes of it.
    let at = |s: DownloadStatus| row("g", Path::new("/models/m.gguf"), 1, s);
    assert_eq!(status_on_resume(&at(S::Completed), true), None);
    assert_eq!(
        status_on_resume(&at(S::Verifying), true),
        Some(S::Verifying)
    );
    assert_eq!(
        status_on_resume(&last_step_failed(at(S::Failed)), true),
        Some(S::Verifying)
    );
    for s in [
        S::Queued,
        S::Downloading,
        S::Paused,
        S::Verifying,
        S::Failed,
    ] {
        assert_eq!(status_on_resume(&at(s), false), Some(S::Queued), "{s:?}");
    }
    // A file whole at its name that this group did not finish is checked by
    // `download_file`, which does not fetch it again when it matches its checksum.
    assert_eq!(status_on_resume(&at(S::Paused), true), Some(S::Queued));
}

/// `row` as `mark_failed` leaves it after the group's last step failed.
fn last_step_failed(mut row: store::Download) -> store::Download {
    let err = last_step_error(&group_meta(None), &AppError::internal("locked"));
    row.status = S::Failed;
    row.error = Some(serde_json::to_string(&err).unwrap());
    row
}

/// P6b review M1: a row that failed while downloading, with a file of the right size at
/// its final name (an older or damaged copy the failed fetch never replaced), is
/// downloaded, and so checked, again on Resume; before, it was added to Installed
/// unchecked. Only a row whose last step failed after its file was checked counts as
/// finished.
#[tokio::test]
async fn resume_checks_a_file_a_failed_download_left_at_its_name() {
    let dir = Scratch::new();
    let older = dir.path().join("Sample-7B-Q8_0.gguf");
    std::fs::write(&older, vec![7u8; 100]).unwrap();
    let store = store::Store::open_in_memory().unwrap();
    recorded(&store, "g", &older, 100, S::Failed).await;
    requeue(&store, "g").await.unwrap();
    assert_eq!(statuses(&store, "g").await, vec![S::Queued]);
    let rows = store.list_downloads(Some("g".into())).await.unwrap();
    assert!(!file_done(&rows[0], true));

    let checked = last_step_error(&group_meta(None), &AppError::internal("locked"));
    mark_failed(&store, "g", &checked).await.unwrap();
    requeue(&store, "g").await.unwrap();
    assert_eq!(statuses(&store, "g").await, vec![S::Verifying]);
}

/// The bug: paused after its first file finished, a group showed "downloading" with a
/// Pause that did nothing and no Resume, and it started again by itself at the next start
/// of the app. A finished file now counts as progress only while the group's task runs.
#[test]
fn a_group_paused_after_its_first_file_is_paused() {
    assert_eq!(group_status(&[S::Verifying, S::Paused], false), S::Paused);
    assert_eq!(status_name(S::Paused), "paused");
    // Also while its task is still ending.
    assert_eq!(group_status(&[S::Verifying, S::Paused], true), S::Paused);
    assert!(!resumes_at_start(&[S::Verifying, S::Paused]));
    assert!(!resumes_at_start(&[S::Verifying, S::Paused, S::Queued]));

    // While the task runs, a finished file is progress.
    assert_eq!(
        group_status(&[S::Verifying, S::Downloading], true),
        S::Downloading
    );
    assert_eq!(
        group_status(&[S::Verifying, S::Queued], true),
        S::Downloading
    );
    assert_eq!(group_status(&[S::Queued, S::Queued], true), S::Queued);
    // Stopped any other way (nothing runs it): it can be resumed.
    assert_eq!(
        group_status(&[S::Verifying, S::Verifying], false),
        S::Paused
    );
    assert_eq!(group_status(&[S::Verifying, S::Queued], false), S::Paused);
    // Done, failed and cancelled.
    assert_eq!(
        group_status(&[S::Completed, S::Completed], false),
        S::Completed
    );
    assert_eq!(group_status(&[S::Verifying, S::Failed], false), S::Failed);
    assert_eq!(
        group_status(&[S::Verifying, S::Cancelled, S::Queued], true),
        S::Cancelled
    );

    // At the next start an interrupted group goes on; a failed or finished one does not.
    assert!(resumes_at_start(&[S::Verifying, S::Downloading, S::Queued]));
    assert!(resumes_at_start(&[S::Verifying, S::Verifying]));
    assert!(!resumes_at_start(&[S::Verifying, S::Failed]));
    assert!(!resumes_at_start(&[S::Completed, S::Completed]));
}

/// P6b review m2: a cancel the app stopped during (closed, or a store error half way)
/// left rows like Verifying and Cancelled: the group showed "cancelled" with no buttons
/// and blocked new downloads of its files for good. Now the cancel is finished at the next
/// start, and until then the group shows as paused, with Cancel and Resume.
#[test]
fn a_cancel_left_half_done_is_finished_and_can_be_cancelled_again() {
    assert_eq!(
        at_start(&[S::Verifying, S::Cancelled], false),
        AtStart::FinishCancel
    );
    assert_eq!(
        at_start(&[S::Cancelled, S::Queued], false),
        AtStart::FinishCancel
    );
    assert_eq!(
        at_start(&[S::Verifying, S::Downloading], false),
        AtStart::Resume
    );
    assert_eq!(at_start(&[S::Verifying, S::Paused], false), AtStart::Leave);
    assert_eq!(at_start(&[S::Completed], false), AtStart::Leave);
    assert_eq!(
        group_status(&[S::Verifying, S::Cancelled], false),
        S::Paused
    );
    // While Cancel stops its task, it shows as cancelled.
    assert_eq!(
        group_status(&[S::Verifying, S::Cancelled], true),
        S::Cancelled
    );
}

/// P6b review m3: Resume waits for a start that is checking and recording a download, so
/// a Download of the same failed group cannot forget it while the resumed one writes its
/// partial file.
#[tokio::test]
async fn resume_waits_for_a_start_in_progress() {
    let dir = Scratch::new();
    let model = dir.path().join("Sample-7B-Q8_0.gguf");
    let store = store::Store::open_in_memory().unwrap();
    recorded(&store, "g", &model, 100, S::Paused).await;
    let manager = DownloadManager::default();
    let starting = manager.starting.lock().await;
    let resume = manager.ready_to_resume(&store, "g");
    tokio::pin!(resume);
    assert!(
        tokio::time::timeout(Duration::from_millis(300), &mut resume)
            .await
            .is_err(),
        "it waits"
    );
    assert_eq!(statuses(&store, "g").await, vec![S::Paused]);
    drop(starting);
    resume.await.unwrap();
    assert_eq!(statuses(&store, "g").await, vec![S::Queued]);
}

/// P6b review m5: checking a file (minutes for a large one) shows as "checking the file"
/// with its progress, instead of "downloading" at 0 bytes. The check of a file that just
/// finished downloading keeps its bytes, so the bar does not go back.
#[tokio::test]
async fn checking_a_file_shows_as_checking() {
    let mut live = Live::default();
    let t = Instant::now();
    live.note("m.gguf", Progress::Checking(5), t);
    assert!(live.checking);
    assert_eq!(live.done["m.gguf"], 5);
    live.note("m.gguf", Progress::Checking(9), t);
    assert_eq!(live.done["m.gguf"], 9);
    live.note("mmproj.gguf", Progress::Bytes(3), t);
    assert!(!live.checking, "downloading again");
    live.note("mmproj.gguf", Progress::Bytes(100), t);
    live.note("mmproj.gguf", Progress::Checking(10), t);
    assert!(live.checking);
    assert_eq!(live.done["mmproj.gguf"], 100);

    let dir = Scratch::new();
    let store = store::Store::open_in_memory().unwrap();
    recorded(&store, "g", &dir.path().join("m.gguf"), 100, S::Downloading).await;
    let manager = DownloadManager::default();
    manager
        .live
        .lock()
        .unwrap()
        .entry("g".into())
        .or_default()
        .note("m.gguf", Progress::Checking(5), t);
    let dto = manager.group_dto(&store, "g").await.unwrap().unwrap();
    assert!(dto.checking);
    assert_eq!(serde_json::to_value(&dto).unwrap()["checking"], true);
}

/// A group's saved metadata: a model download, or (`image_file_for`) the image file of
/// the installed model at that path.
fn group_meta(image_file_for: Option<&Path>) -> GroupMeta {
    GroupMeta {
        repo: "example-quants/Sample-7B-GGUF".into(),
        commit: "4".repeat(40),
        label: "Q4_K_M".into(),
        model_files: Vec::new(),
        projector: None,
        catalog_id: None,
        hub: None,
        parameters: None,
        image_file_for: image_file_for.map(|p| p.display().to_string()),
        speedup_file_for: None,
        image_files: None,
        speedup_files: None,
        generator: None,
        file_only: false,
        lora: None,
        voice: None,
        upscaler: None,
    }
}

/// One file of a new download, written to `dest`.
fn file(dest: &Path, size: u64) -> (FileSpec, PathBuf) {
    let spec = FileSpec {
        repo: "example-quants/Sample-7B-GGUF".into(),
        commit: "4".repeat(40),
        path: dest.file_name().unwrap().to_string_lossy().into_owned(),
        size,
        sha256: Some("ab".repeat(32)),
    };
    (spec, dest.to_path_buf())
}

/// [`plan_start`] for a new download of `new` writing `dests`, with the groups' saved
/// metadata `metas` and the groups whose task runs.
fn plan<P: AsRef<Path>>(
    new: &GroupMeta,
    dests: &[P],
    rows: &[store::Download],
    metas: &[(&str, GroupMeta)],
    running: &[&str],
) -> Start {
    let dests: Vec<String> = dests
        .iter()
        .map(|p| p.as_ref().display().to_string())
        .collect();
    plan_start(
        new,
        &dests,
        rows,
        |g| {
            metas
                .iter()
                .find(|(id, _)| *id == g)
                .map(|(_, m)| m.clone())
        },
        |g| running.contains(&g),
        |_| false,
    )
}

/// [`plan`] with the groups being cancelled.
fn plan_while_cancelling<P: AsRef<Path>>(
    new: &GroupMeta,
    dests: &[P],
    rows: &[store::Download],
    metas: &[(&str, GroupMeta)],
    cancelling: &[&str],
) -> Start {
    let dests: Vec<String> = dests
        .iter()
        .map(|p| p.as_ref().display().to_string())
        .collect();
    plan_start(
        new,
        &dests,
        rows,
        |g| {
            metas
                .iter()
                .find(|(id, _)| *id == g)
                .map(|(_, m)| m.clone())
        },
        |_| false,
        |g| cancelling.contains(&g),
    )
}

async fn set_all(store: &store::Store, group: &str, status: DownloadStatus) {
    for r in store.list_downloads(Some(group.into())).await.unwrap() {
        store
            .update_download(
                r.id,
                DownloadPatch {
                    status: Some(status),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
    }
}

/// The bug: two downloads of one file (a double click on Download, Download again after
/// Back, two models of one repository sharing one image file, "Download the image file")
/// wrote the same partial file at once and spoiled each other. And (P2 review, m5)
/// "Download the image file" followed any download of that file: asked for Q4, it could
/// restart a paused download of Q8 (gigabytes), show its progress and errors, and add Q8
/// to Installed instead of recording the image file; a failed one was resumed for ever
/// instead of starting afresh.
#[test]
fn two_downloads_never_write_one_file() {
    let dir = Path::new("/models/example-quants/Sample-7B-GGUF");
    let q4 = dir.join("Sample-7B-Q4_K_M.gguf");
    let q8 = dir.join("Sample-7B-Q8_0.gguf");
    let image = dir.join("mmproj-Sample-F16.gguf");
    let model = group_meta(None);
    let image_for_q4 = group_meta(Some(q4.as_path()));
    let image_for_q8 = group_meta(Some(q8.as_path()));
    let metas = [
        ("a", model.clone()),
        ("q8", model.clone()),
        ("img4", image_for_q4.clone()),
    ];
    let browse_q4 = |s: DownloadStatus| vec![row("a", &q4, 1, s), row("a", &image, 1, s)];

    // The same model again: that download is it, going on when it stopped, and started
    // afresh in its place when it failed.
    let running = browse_q4(S::Downloading);
    let both: [&Path; 2] = [&q4, &image];
    assert_eq!(
        plan(&model, &both, &running, &metas, &["a"]),
        Start::Join("a".into())
    );
    assert_eq!(
        plan(&model, &[&q4], &running, &metas, &["a"]),
        Start::Join("a".into())
    );
    let paused = browse_q4(S::Paused);
    assert_eq!(
        plan(&model, &both, &paused, &metas, &[]),
        Start::Resume("a".into())
    );
    let failed = vec![
        row("a", &q4, 1, S::Verifying),
        row("a", &image, 1, S::Failed),
    ];
    assert_eq!(
        plan(&model, &both, &failed, &metas, &[]),
        Start::Replace("a".into())
    );
    // Another model of the repository that shares the image file waits for it.
    assert_eq!(
        plan(&model, &[&q8, &image], &running, &metas, &["a"]),
        Start::Busy { running: true }
    );
    assert_eq!(plan(&model, &[&q8], &running, &metas, &["a"]), Start::New);

    // The image file for Q4 while a download of Q8 writes it: refused, and that download is
    // left as it is, running or paused.
    let browse_q8 = |s: DownloadStatus| vec![row("q8", &q8, 1, s), row("q8", &image, 1, s)];
    for (rows, running) in [
        (browse_q8(S::Paused), &[][..]),
        (browse_q8(S::Downloading), &["q8"][..]),
        (browse_q8(S::Failed), &[][..]),
    ] {
        assert_eq!(
            plan(&image_for_q4, &[&image], &rows, &metas, running),
            Start::Busy {
                running: !running.is_empty()
            }
        );
    }
    // The image file for Q4 asked for again follows its own download.
    let img4 = |s: DownloadStatus| vec![row("img4", &image, 1, s)];
    let single: [&Path; 1] = [&image];
    assert_eq!(
        plan(
            &image_for_q4,
            &single,
            &img4(S::Downloading),
            &metas,
            &["img4"]
        ),
        Start::Join("img4".into())
    );
    assert_eq!(
        plan(&image_for_q4, &single, &img4(S::Paused), &metas, &[]),
        Start::Resume("img4".into())
    );
    assert_eq!(
        plan(&image_for_q4, &single, &img4(S::Failed), &metas, &[]),
        Start::Replace("img4".into())
    );
    // ... but not for another model, or a model download that writes that file.
    assert_eq!(
        plan(&image_for_q8, &single, &img4(S::Paused), &metas, &[]),
        Start::Busy { running: false }
    );
    assert_eq!(
        plan(&model, &[&q8, &image], &img4(S::Paused), &metas, &[]),
        Start::Busy { running: false }
    );

    // A done download writes nothing. P6b round 2: one left cancelled (its cancel did not
    // finish) still writes its files, so the same model goes on with it.
    let over = vec![row("a", &q4, 1, S::Completed)];
    assert_eq!(plan(&model, &[&q4], &over, &metas, &[]), Start::New);
    let left = vec![row("q8", &q4, 1, S::Cancelled)];
    assert_eq!(
        plan(&model, &[&q4], &left, &metas, &[]),
        Start::Resume("q8".into())
    );
    assert_eq!(plan(&model, &[&q4], &[], &metas, &[]), Start::New);
    // A download whose saved metadata cannot be read is left alone.
    let unknown = vec![row("lost", &q4, 1, S::Paused)];
    assert_eq!(
        plan(&model, &[&q4], &unknown, &metas, &[]),
        Start::Busy { running: false }
    );

    let err = busy_error(Fetching::Model, true);
    assert_eq!(err.code, "already_downloading");
    assert_eq!(
        err.message,
        "One of this model's files is already being downloaded."
    );
    assert!(err.next_step.contains("Downloads"));
    let err = busy_error(Fetching::ImageFile, true);
    assert_eq!(
        err.message,
        "This image file is already being downloaded with another model. This model uses it too once that download is done."
    );
    // P6b review nit: a download that is paused or failed is not "being downloaded".
    let err = busy_error(Fetching::Model, false);
    assert_eq!(
        err.message,
        "One of this model's files is part of another download, which has stopped."
    );
    assert_eq!(
        err.next_step,
        "Resume or cancel that download in Downloads, then try again."
    );
    let err = busy_error(Fetching::ImageFile, false);
    assert_eq!(
        err.message,
        "This image file is part of another model's download, which has stopped. This model uses it too once that download is done."
    );
    assert!(!err.message.contains("being downloaded"));
    // 0.2.0 (ruling S10-lora-words): a LoRA's file is never called a model's.
    let err = busy_error(Fetching::Lora, true);
    assert_eq!(
        (err.code.as_str(), err.message.as_str()),
        (
            "already_downloading",
            "This LoRA's file is already being downloaded."
        )
    );
    let err = busy_error(Fetching::Lora, false);
    assert_eq!(
        (err.message.as_str(), err.next_step.as_str()),
        (
            "This LoRA's file is part of another download, which has stopped.",
            "Resume or cancel that download in Downloads, then try again."
        )
    );
}

/// Checking and recording are one step: two starts at once (a double click on Download)
/// record one download, and the second follows it.
#[tokio::test]
async fn two_starts_at_once_record_one_download() {
    let dir = Path::new("/models/example-quants/Sample-7B-GGUF");
    let files = vec![
        file(&dir.join("Sample-7B-Q4_K_M.gguf"), 100),
        file(&dir.join("mmproj-Sample-F16.gguf"), 50),
    ];
    let store = store::Store::open_in_memory().unwrap();
    let manager = DownloadManager::default();
    let meta = group_meta(None);
    let (a, b) = tokio::join!(
        manager.record(&store, &meta, &files),
        manager.record(&store, &meta, &files)
    );
    let groups: std::collections::BTreeSet<String> = store
        .list_downloads(None)
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.group_id)
        .collect();
    assert_eq!(groups.len(), 1, "one download");
    let id = groups.into_iter().next().unwrap();
    match (a.unwrap(), b.unwrap()) {
        (Recorded::New(first), Recorded::Resume(second))
        | (Recorded::Resume(second), Recorded::New(first)) => {
            assert_eq!((first, second), (id.clone(), id));
        }
        other => panic!("{other:?}"),
    }
}

/// P6b review m1: Delete of a model cancels the image file still downloading for it (and
/// waits for that download to stop), so the new image file is not left behind; only that
/// model's, not another model's or a model download, and not one that finished.
#[tokio::test]
async fn delete_cancels_only_the_image_file_downloading_for_that_model() {
    let dir = Scratch::new();
    let q4 = dir.path().join("Sample-7B-Q4_K_M.gguf");
    let q8 = dir.path().join("Sample-7B-Q8_0.gguf");
    let store = store::Store::open_in_memory().unwrap();
    let manager = DownloadManager::default();
    let new = |r: Recorded| match r {
        Recorded::New(g) => g,
        other => panic!("a new download, not {other:?}"),
    };
    let image_for_q4 = new(manager
        .record(
            &store,
            &group_meta(Some(q4.as_path())),
            &[file(&dir.path().join("mmproj-A-F16.gguf"), 50)],
        )
        .await
        .unwrap());
    new(manager
        .record(
            &store,
            &group_meta(Some(q8.as_path())),
            &[file(&dir.path().join("mmproj-B-F16.gguf"), 50)],
        )
        .await
        .unwrap());
    new(manager
        .record(
            &store,
            &group_meta(None),
            &[file(&dir.path().join("Sample-7B-BF16.gguf"), 100)],
        )
        .await
        .unwrap());
    let q4 = q4.display().to_string();
    assert_eq!(
        image_file_downloads_for(&store, &q4).await.unwrap(),
        vec![image_for_q4.clone()]
    );
    set_all(&store, &image_for_q4, S::Completed).await;
    assert!(
        image_file_downloads_for(&store, &q4)
            .await
            .unwrap()
            .is_empty()
    );
}

/// P2 review m5, end to end on the saved downloads: the image file for Q4 while a paused
/// download of Q8 writes it is refused and that download is left paused; once it is gone
/// the image file starts; asked for again while paused it goes on; failed, a new download
/// takes its place and keeps the partial file to go on from; and the image file for Q8
/// meanwhile is refused.
#[tokio::test]
async fn the_image_file_joins_only_its_own_models_download() {
    let dir = Scratch::new();
    let q4 = dir.path().join("Sample-7B-Q4_K_M.gguf");
    let q8 = dir.path().join("Sample-7B-Q8_0.gguf");
    let image = dir.path().join("mmproj-Sample-F16.gguf");
    let store = store::Store::open_in_memory().unwrap();
    let manager = DownloadManager::default();
    let Recorded::New(browse_q8) = manager
        .record(
            &store,
            &group_meta(None),
            &[file(&q8, 100), file(&image, 50)],
        )
        .await
        .unwrap()
    else {
        panic!("a new download")
    };
    set_all(&store, &browse_q8, S::Paused).await;

    let for_q4 = group_meta(Some(q4.as_path()));
    let err = manager
        .record(&store, &for_q4, &[file(&image, 50)])
        .await
        .unwrap_err();
    assert_eq!(err.code, "already_downloading");
    assert_eq!(
        statuses(&store, &browse_q8).await,
        vec![S::Paused, S::Paused]
    );

    store.delete_download_group(browse_q8).await.unwrap();
    let Recorded::New(img) = manager
        .record(&store, &for_q4, &[file(&image, 50)])
        .await
        .unwrap()
    else {
        panic!("a new download")
    };
    set_all(&store, &img, S::Paused).await;
    let again = manager
        .record(&store, &for_q4, &[file(&image, 50)])
        .await
        .unwrap();
    assert!(
        matches!(again, Recorded::Resume(ref g) if *g == img),
        "{again:?}"
    );
    assert_eq!(statuses(&store, &img).await, vec![S::Queued]);

    set_all(&store, &img, S::Failed).await;
    let part = PathBuf::from(format!("{}.part", image.display()));
    std::fs::write(&part, b"partial").unwrap();
    let Recorded::Replaced { new, old } = manager
        .record(&store, &for_q4, &[file(&image, 50)])
        .await
        .unwrap()
    else {
        panic!("a download in place of the failed one")
    };
    assert_ne!(new, img);
    assert_eq!(old.map(|d| d.status).as_deref(), Some("cancelled"));
    assert!(store.list_downloads(Some(img)).await.unwrap().is_empty());
    assert_eq!(statuses(&store, &new).await, vec![S::Queued]);
    assert!(part.exists(), "its partial file stays to go on from");

    let err = manager
        .record(&store, &group_meta(Some(q8.as_path())), &[file(&image, 50)])
        .await
        .unwrap_err();
    assert_eq!(err.code, "already_downloading");
    assert_eq!(statuses(&store, &new).await, vec![S::Queued]);
}

/// The bug of P6: Cancel deleted only the partial files, so a file the group had finished
/// (often gigabytes) stayed on disk. P6b review C1: Cancel then deleted every whole file
/// at a row's final name, also one the download only found there (another app's copy, a
/// model taken off the list, a file copied in by hand) or one a failed fetch never
/// replaced. Now it deletes only the files the group wrote itself, inside the models folder
/// once links are followed, that no installed model uses; when unsure, the file stays.
#[test]
fn cancel_deletes_only_files_the_download_wrote() {
    let dir = Scratch::new();
    let models = dir.path().join("models");
    let repo = models.join("example-quants/Sample-7B-GGUF");
    std::fs::create_dir_all(&repo).unwrap();
    let q8 = repo.join("Sample-7B-Q8_0.gguf");
    let image = repo.join("mmproj-Sample-F16.gguf");
    std::fs::write(&q8, vec![1u8; 100]).unwrap();
    std::fs::write(&image, vec![2u8; 50]).unwrap();
    let rows = vec![
        row("g", &q8, 100, S::Verifying),
        row("g", &image, 50, S::Verifying),
        row("g", &repo.join("Sample-7B-BF16.gguf"), 10, S::Downloading),
    ];
    let text = |p: &PathBuf| p.display().to_string();
    let both = vec![text(&q8), text(&image)];
    let root = Some(models.as_path());
    let used =
        |models: Vec<store::ModelRecord>| move |p: &Path| crate::hub::used_by_installed(&models, p);
    // Both written by the group, nothing installed uses them: both go.
    assert_eq!(
        files_to_delete_on_cancel(&rows, &both, root, used(Vec::new())),
        vec![q8.clone(), image.clone()]
    );
    // The image file was found in place (the same file already there): it stays.
    assert_eq!(
        files_to_delete_on_cancel(&rows, &[text(&q8)], root, used(Vec::new())),
        vec![q8.clone()]
    );
    assert!(files_to_delete_on_cancel(&rows, &[], root, used(Vec::new())).is_empty());
    // Another model of the repository is installed next to the image file (a load finds
    // it there), or has it recorded: the image file stays.
    let q4 = repo.join("Sample-7B-Q4_K_M.gguf");
    std::fs::write(&q4, vec![3u8; 10]).unwrap();
    assert_eq!(
        files_to_delete_on_cancel(&rows, &both, root, used(vec![installed(&q4, None)])),
        vec![q8.clone()]
    );
    // A model on the list downloaded again: its file stays.
    assert!(
        files_to_delete_on_cancel(&rows, &both, root, used(vec![installed(&q8, None)])).is_empty()
    );
    // Every shard of a split model on the list stays.
    let shard2 = repo.join("Sample-7B-Q2_K-00002-of-00002.gguf");
    std::fs::write(&shard2, vec![4u8; 10]).unwrap();
    let split = installed(&repo.join("Sample-7B-Q2_K-00001-of-00002.gguf"), None);
    assert!(
        files_to_delete_on_cancel(
            &[row("g", &shard2, 10, S::Verifying)],
            &[text(&shard2)],
            root,
            used(vec![split])
        )
        .is_empty()
    );
    // Not whole (another size): not the file the group wrote.
    assert!(
        files_to_delete_on_cancel(&[row("g", &q8, 101, S::Verifying)], &both, root, |_| false)
            .is_empty()
    );
    // Written, then the last step failed: deleted. A failed row's older file that its
    // fetch never replaced stays, whatever its size.
    assert_eq!(
        files_to_delete_on_cancel(
            &[
                last_step_failed(row("g", &q8, 100, S::Failed)),
                row("g", &image, 50, S::Failed)
            ],
            &[text(&q8)],
            root,
            |_| false
        ),
        vec![q8.clone()]
    );
    // Outside the folder it may be in, or no folder known: nothing goes.
    let other = dir.path().join("elsewhere");
    std::fs::create_dir_all(&other).unwrap();
    assert!(files_to_delete_on_cancel(&rows, &both, Some(other.as_path()), |_| false).is_empty());
    assert!(files_to_delete_on_cancel(&rows, &both, None, |_| false).is_empty());
}

/// P6b review C1, on the saved downloads: Cancel discards the partial files, deletes only
/// the files the download wrote, and forgets the group; the same file found in place and a
/// failed row's older file survive.
#[tokio::test]
async fn a_cancelled_download_keeps_what_it_did_not_write() {
    let dir = Scratch::new();
    let models = dir.path().join("models");
    let repo = models.join("example-quants/Sample-7B-GGUF");
    std::fs::create_dir_all(&repo).unwrap();
    let wrote = repo.join("Sample-7B-Q8_0-00001-of-00002.gguf");
    let found = repo.join("mmproj-Sample-F16.gguf");
    let older = repo.join("Sample-7B-Q8_0-00002-of-00002.gguf");
    std::fs::write(&wrote, vec![1u8; 100]).unwrap();
    std::fs::write(&found, vec![2u8; 50]).unwrap();
    std::fs::write(&older, vec![3u8; 30]).unwrap();
    let part = PathBuf::from(format!("{}.part", older.display()));
    std::fs::write(&part, b"partial").unwrap();
    let store = store::Store::open_in_memory().unwrap();
    recorded(&store, "g", &wrote, 100, S::Verifying).await;
    recorded(&store, "g", &found, 50, S::Verifying).await;
    recorded(&store, "g", &older, 30, S::Failed).await;
    note_written(&store, "g", &wrote.display().to_string())
        .await
        .unwrap();
    clean_up(&store, "g", &models, None).await.unwrap();
    assert!(!wrote.exists(), "the file it wrote goes");
    assert!(found.exists(), "the same file found in place stays");
    assert!(
        older.exists(),
        "the older file a failed fetch never replaced stays"
    );
    assert!(!part.exists(), "its partial file goes");
    assert!(
        store
            .list_downloads(Some("g".into()))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(written_by(&store, "g").await.is_empty());
}

/// 0.1.0 Studio: *Download again* of a picture model fetches a damaged shared part again
/// (FLUX.2 klein's text encoder, which Z-Image could share); cancelled, it never deletes a
/// file an installed picture or video model uses.
#[tokio::test]
async fn a_cancelled_download_keeps_a_file_a_picture_model_uses() {
    let dir = Scratch::new();
    let models = dir.path().join("models");
    let repo = models.join("unsloth").join("Qwen3-4B-GGUF");
    std::fs::create_dir_all(&repo).unwrap();
    let encoder = repo.join("Qwen3-4B-Q4_K_M.gguf");
    let diffusion = repo.join("flux-2-klein-4b-Q4_0.gguf");
    std::fs::write(&encoder, vec![1u8; 100]).unwrap();
    std::fs::write(&diffusion, vec![2u8; 50]).unwrap();
    let store = store::Store::open_in_memory().unwrap();
    store
        .insert_gen_model(store::NewGenModel {
            id: "z-image-turbo-q4".into(),
            catalog_id: Some("z-image-turbo-q4".into()),
            name: "Z-Image Turbo".into(),
            kind: "image".into(),
            family: "z-image-turbo".into(),
            recipe_id: Some("z-image-turbo".into()),
            parts: serde_json::json!([{"role": "llm", "file": encoder.display().to_string()}]),
            size_bytes: 100,
            source: store::GenSource::Catalog,
        })
        .await
        .unwrap();
    recorded(&store, "g", &encoder, 100, S::Verifying).await;
    recorded(&store, "g", &diffusion, 50, S::Verifying).await;
    for file in [&encoder, &diffusion] {
        note_written(&store, "g", &file.display().to_string())
            .await
            .unwrap();
    }
    clean_up(&store, "g", &models, None).await.unwrap();
    assert!(encoder.exists(), "Z-Image uses it");
    assert!(!diffusion.exists(), "nothing else uses it");
}

/// P6b review C1: a file the download wrote through a folder linked to somewhere outside
/// the models folder (another drive) stays on Cancel.
#[cfg(unix)]
#[tokio::test]
async fn a_cancelled_download_leaves_a_linked_folder_alone() {
    let dir = Scratch::new();
    let models = dir.path().join("models");
    let outside = dir.path().join("other-drive/example-quants");
    std::fs::create_dir_all(&models).unwrap();
    std::fs::create_dir_all(outside.join("Sample-7B-GGUF")).unwrap();
    std::os::unix::fs::symlink(&outside, models.join("example-quants")).unwrap();
    let linked = models.join("example-quants/Sample-7B-GGUF/Sample-7B-Q8_0.gguf");
    std::fs::write(&linked, vec![1u8; 100]).unwrap();
    let store = store::Store::open_in_memory().unwrap();
    recorded(&store, "g", &linked, 100, S::Verifying).await;
    note_written(&store, "g", &linked.display().to_string())
        .await
        .unwrap();
    clean_up(&store, "g", &models, None).await.unwrap();
    assert!(linked.exists());
}

/// The bug: when adding the finished model to Installed (or recording an image file on
/// its model) failed, the error went only to the log: the rows stayed "verifying", the
/// group showed 100% with a Pause that did nothing, and it started again at every start
/// of the app. Now its rows fail with the error in plain words, and Resume tries that
/// step again without downloading anything.
#[tokio::test]
async fn a_failed_last_step_shows_its_error_and_resumes_without_downloading() {
    let dir = Scratch::new();
    let model = dir.path().join("Sample-7B-Q8_0.gguf");
    let image = dir.path().join("mmproj-Sample-F16.gguf");
    std::fs::write(&model, vec![0u8; 100]).unwrap();
    std::fs::write(&image, vec![0u8; 50]).unwrap();
    let store = store::Store::open_in_memory().unwrap();
    recorded(&store, "g", &model, 100, S::Verifying).await;
    recorded(&store, "g", &image, 50, S::Verifying).await;
    let cause = AppError::new(
        "not_gguf",
        "This file is not a GGUF model the app can read.",
        "Pick a .gguf file.",
        "bad magic",
    );
    mark_failed(&store, "g", &last_step_error(&group_meta(None), &cause))
        .await
        .unwrap();
    let now = statuses(&store, "g").await;
    assert_eq!(now, vec![S::Failed, S::Failed]);
    assert_eq!(status_name(group_status(&now, false)), "error");
    assert!(!resumes_at_start(&now), "it does not start again by itself");
    let rows = store.list_downloads(Some("g".into())).await.unwrap();
    let shown: AppError = serde_json::from_str(rows[0].error.as_deref().unwrap()).unwrap();
    assert_eq!(shown.code, "download_not_added");
    assert_eq!(
        shown.message,
        "The model was downloaded, but it could not be added to Installed. This file is not a GGUF model the app can read."
    );
    assert_eq!(
        shown.next_step,
        "Resume to try again. If it fails again, cancel the download."
    );
    assert_eq!(shown.details, "not_gguf: bad magic");

    requeue(&store, "g").await.unwrap();
    assert_eq!(
        statuses(&store, "g").await,
        vec![S::Verifying, S::Verifying]
    );
    let rows = store.list_downloads(Some("g".into())).await.unwrap();
    assert!(rows.iter().all(|r| r.error.is_none()));

    let image_step = last_step_error(
        &group_meta(Some(Path::new("/models/m.gguf"))),
        &AppError::internal("locked"),
    );
    assert_eq!(
        image_step.message,
        "The image file was downloaded, but it could not be added to its model. Something went wrong inside the app."
    );
    // 0.1.0 Studio: a picture or video model is added to Studio, not to Installed.
    let studio_step = last_step_error(
        &GroupMeta {
            generator: Some(klein()),
            ..group_meta(None)
        },
        &AppError::internal("locked"),
    );
    assert_eq!(
        studio_step.message,
        "The model was downloaded, but it could not be added to Studio. Something went wrong inside the app."
    );
    // 0.7.0: an upscaler too. One that is no upscaler this version runs is refused in its own
    // words: its file is gone, so Resume could only fetch it to be refused again.
    let upscaler = GroupMeta {
        upscaler: Some(crate::studio::upscalers::UpscalerGroup {
            id: "a".into(),
            name: "A".into(),
            scale: 4,
            repo: "someone/A".into(),
            revision: "c".repeat(40),
            path: "a.safetensors".into(),
            size: 1,
            sha256: "a".repeat(64),
        }),
        ..group_meta(None)
    };
    assert_eq!(
        last_step_error(&upscaler, &AppError::internal("locked")).message,
        "The upscaler was downloaded, but it could not be added to Studio. Something went wrong inside the app."
    );
    let refusal = studio_errors::not_supported_yet(studio_errors::NOT_A_RUNNABLE_FILE);
    assert!(refused_for_good(&upscaler, &refusal));
    assert!(!refused_for_good(&upscaler, &AppError::internal("locked")));
    assert!(!refused_for_good(&group_meta(None), &refusal));
}

/// P6b round 2 (verification H, H2, H3): a group left with a cancelled row (its cancel
/// did not finish) still writes its files. Before, it counted as writing nothing: the same
/// model, another model sharing the image file, or "Download the image file" started a
/// second download of the same partial file, which the old group's cancel then deleted.
/// Now the same model goes on with it and anything else is refused; and while a cancel
/// runs (its marker saved), nothing follows that download or starts beside it.
#[test]
fn a_download_left_cancelled_still_writes_its_files() {
    let dir = Path::new("/models/example-quants/Sample-7B-GGUF");
    let q4 = dir.join("Sample-7B-Q4_K_M.gguf");
    let q8 = dir.join("Sample-7B-Q8_0.gguf");
    let image = dir.join("mmproj-Sample-F16.gguf");
    let model = group_meta(None);
    let metas = [("g1", model.clone())];
    let solo = vec![row("g1", &q4, 1, S::Cancelled)];
    assert_eq!(
        plan(&model, &[&q4], &solo, &metas, &[]),
        Start::Resume("g1".into())
    );
    let left = vec![
        row("g1", &q4, 1, S::Verifying),
        row("g1", &image, 1, S::Cancelled),
    ];
    assert_eq!(
        plan(&model, &[&q8, &image], &left, &metas, &[]),
        Start::Busy { running: false }
    );
    assert_eq!(
        plan(
            &group_meta(Some(q4.as_path())),
            &[&image],
            &left,
            &metas,
            &[]
        ),
        Start::Busy { running: false }
    );
    let both: [&Path; 2] = [&q4, &image];
    for new in [&model, &group_meta(Some(q8.as_path()))] {
        assert_eq!(
            plan_while_cancelling(new, &both, &left, &metas, &["g1"]),
            Start::Cancelling
        );
    }
    let err = cancelling_error(Fetching::Model);
    assert_eq!(err.code, "download_cancelling");
    assert_eq!(
        err.message,
        "One of this model's files is part of a download that is being cancelled."
    );
    assert_eq!(err.next_step, "Wait a moment, then try again.");
    assert_eq!(
        cancelling_error(Fetching::ImageFile).message,
        "This image file is part of a download that is being cancelled."
    );
    assert_eq!(
        cancelling_error(Fetching::Lora).message,
        "This LoRA's file is part of a download that is being cancelled."
    );
}

/// P6b round 2 (verification H): a cancel deletes only its own partial files, never one
/// another download not finished yet writes (a download of the same file that started
/// while this one's cancel had not finished), and it forgets its marker.
#[tokio::test]
async fn a_cancel_never_deletes_another_downloads_partial_file() {
    let dir = Scratch::new();
    let models = dir.path().join("models");
    let repo = models.join("example-quants/Sample-7B-GGUF");
    std::fs::create_dir_all(&repo).unwrap();
    let shared = repo.join("Solo-Q4_K_M.gguf");
    let own = repo.join("Own-Q4_K_M.gguf");
    let store = store::Store::open_in_memory().unwrap();
    recorded(&store, "g1", &shared, 4000, S::Cancelled).await;
    recorded(&store, "g1", &own, 10, S::Cancelled).await;
    recorded(&store, "g2", &shared, 4000, S::Downloading).await;
    store
        .set_setting(&cancelling_key("g1"), &true)
        .await
        .unwrap();
    let part = |p: &Path| PathBuf::from(format!("{}.part", p.display()));
    std::fs::write(part(&shared), vec![1u8; 3000]).unwrap();
    std::fs::write(part(&own), vec![1u8; 5]).unwrap();
    clean_up(&store, "g1", &models, None).await.unwrap();
    assert!(
        part(&shared).exists(),
        "the partial file another download writes stays"
    );
    assert!(!part(&own).exists(), "its own partial file goes");
    assert!(
        store
            .list_downloads(Some("g1".into()))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(!is_cancelling(&store, "g1").await);
    assert_eq!(statuses(&store, "g2").await, vec![S::Downloading]);
}

/// P6b round 2 (verification H4): Resume of a download while another download writes one
/// of its files is refused (both would append to one partial file), and a download being
/// cancelled cannot be resumed.
#[tokio::test]
async fn resume_refuses_while_another_download_writes_its_file() {
    let dir = Scratch::new();
    let solo = dir.path().join("Solo-Q4_K_M.gguf");
    let store = store::Store::open_in_memory().unwrap();
    recorded(&store, "g1", &solo, 4000, S::Cancelled).await;
    recorded(&store, "g2", &solo, 4000, S::Downloading).await;
    let manager = DownloadManager::default();
    let err = manager.ready_to_resume(&store, "g1").await.unwrap_err();
    assert_eq!(err.code, "already_downloading");
    assert_eq!(statuses(&store, "g1").await, vec![S::Cancelled]);

    let other = dir.path().join("Other-Q4_K_M.gguf");
    recorded(&store, "g3", &other, 10, S::Paused).await;
    store
        .set_setting(&cancelling_key("g3"), &true)
        .await
        .unwrap();
    let err = manager.ready_to_resume(&store, "g3").await.unwrap_err();
    assert_eq!(err.code, "download_cancelling");
    assert_eq!(statuses(&store, "g3").await, vec![S::Paused]);
}

/// P6b round 2 (verification K): Delete of a model cancels its image file's download, and
/// that cancel deletes the image file the download wrote although the model being deleted
/// would find it next to itself. A plain Cancel keeps it: the model uses it at its next
/// load.
#[tokio::test]
async fn delete_removes_the_image_file_its_cancelled_download_wrote() {
    let dir = Scratch::new();
    let models = dir.path().join("models");
    let folder = models.join("k/K-GGUF");
    std::fs::create_dir_all(&folder).unwrap();
    let model = folder.join("K-Q4.gguf");
    let image = folder.join("mmproj-K-F16.gguf");
    std::fs::write(&model, vec![1u8; 100]).unwrap();
    std::fs::write(&image, vec![2u8; 50]).unwrap();
    let model_text = model.display().to_string();
    let store = store::Store::open_in_memory().unwrap();
    store
        .upsert_model(store::ModelInput {
            path: model_text.clone(),
            repo: Some("k/K-GGUF".into()),
            file_name: "K-Q4.gguf".into(),
            size_bytes: 100,
            sha256: None,
            gguf_summary: serde_json::json!({}),
            source: ModelSource::Download,
        })
        .await
        .unwrap();
    let image_download = |group: &'static str| {
        let store = &store;
        let image = &image;
        let meta = group_meta(Some(model.as_path()));
        async move {
            store.set_setting(&meta_key(group), &meta).await.unwrap();
            recorded(store, group, image, 50, S::Verifying).await;
            note_written(store, group, &image.display().to_string())
                .await
                .unwrap();
        }
    };
    image_download("plain").await;
    clean_up(&store, "plain", &models, None).await.unwrap();
    assert!(
        image.exists(),
        "a plain Cancel keeps it for the model next to it"
    );
    image_download("delete").await;
    clean_up(&store, "delete", &models, Some(&model_text))
        .await
        .unwrap();
    assert!(
        !image.exists(),
        "Delete's cancel removes the image file it wrote"
    );
    assert!(model.exists());
}

/// The fake task of a group for the tests of Cancel: its stop token and its `ended`.
fn fake_task(manager: &DownloadManager, group: &str) -> (CancellationToken, CancellationToken) {
    let (token, ended) = (CancellationToken::new(), CancellationToken::new());
    manager.running.lock().unwrap().insert(
        group.into(),
        Running {
            token: token.clone(),
            paused: false,
            ended: ended.clone(),
            id: 0,
        },
    );
    (token, ended)
}

/// P6b round 2 (verification items 4 and 6): Cancel saves its marker and stops the task,
/// says "cancelling" at once, and waits for the task without holding up other downloads
/// (before, every Download, Resume, Cancel and Delete waited up to 30 s behind it). Once
/// the task has ended the download goes, with its marker.
#[tokio::test]
async fn cancel_marks_the_download_and_lets_others_go_on_while_it_waits() {
    let dir = Scratch::new();
    let models = dir.path().join("models");
    std::fs::create_dir_all(&models).unwrap();
    let model = models.join("Sample-7B-Q8_0.gguf");
    let store = store::Store::open_in_memory().unwrap();
    recorded(&store, "g", &model, 100, S::Downloading).await;
    let manager = DownloadManager::default();
    let (token, ended) = fake_task(&manager, "g");
    let shown = Arc::new(StdMutex::new(Vec::<String>::new()));
    let seen = shown.clone();
    let cancel = manager.cancel_core(
        &store,
        &models,
        "g",
        None,
        Duration::from_secs(10),
        move |d: DownloadGroupDto| seen.lock().unwrap().push(d.status),
    );
    tokio::pin!(cancel);
    assert!(
        tokio::time::timeout(Duration::from_millis(200), &mut cancel)
            .await
            .is_err(),
        "it waits for the task"
    );
    assert!(token.is_cancelled());
    assert!(is_cancelling(&store, "g").await);
    assert!(
        manager.starting.try_lock().is_ok(),
        "a start or resume goes on meanwhile"
    );
    assert_eq!(
        shown.lock().unwrap().clone(),
        vec!["cancelling".to_string()]
    );
    manager.running.lock().unwrap().remove("g");
    ended.cancel();
    cancel.await.unwrap();
    assert!(
        store
            .list_downloads(Some("g".into()))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(!is_cancelling(&store, "g").await);
    assert_eq!(
        shown.lock().unwrap().last().map(String::as_str),
        Some("cancelled")
    );
}

/// P6b round 2 (verification items 3 and 4): a cancel whose task did not end in time
/// leaves the download "cancelling" (not "downloading" or "paused"), with its rows, and the
/// next start finishes it whatever its rows say: the last file had finished (nothing was
/// marked cancelled), or the task was stuck (still "downloading"). A download that was
/// done before the cancel could stop it is done.
#[tokio::test]
async fn a_cancel_cut_short_says_cancelling_and_is_finished_at_the_next_start() {
    let dir = Scratch::new();
    let models = dir.path().join("models");
    std::fs::create_dir_all(&models).unwrap();
    let model = models.join("Sample-7B-Q8_0.gguf");
    let store = store::Store::open_in_memory().unwrap();
    recorded(&store, "g", &model, 100, S::Downloading).await;
    let manager = DownloadManager::default();
    let _task = fake_task(&manager, "g");
    let err = manager
        .cancel_core(
            &store,
            &models,
            "g",
            None,
            Duration::from_millis(50),
            |_| {},
        )
        .await
        .unwrap_err();
    assert_eq!(err.code, "download_stopping");
    assert!(is_cancelling(&store, "g").await);
    manager.running.lock().unwrap().remove("g");
    let dto = manager.group_dto(&store, "g").await.unwrap().unwrap();
    assert_eq!(dto.status, "cancelling");
    assert_eq!(statuses(&store, "g").await, vec![S::Downloading]);
    assert_eq!(at_start(&[S::Verifying], true), AtStart::FinishCancel);
    assert_eq!(at_start(&[S::Downloading], true), AtStart::FinishCancel);
    assert_eq!(
        at_start(&[S::Verifying, S::Downloading], false),
        AtStart::Resume
    );
    set_all(&store, "g", S::Completed).await;
    let dto = manager.group_dto(&store, "g").await.unwrap().unwrap();
    assert_eq!(dto.status, "done");
}

/// P6b round 2 (verification item 7): a group's task that panics still ends: its entry
/// goes and `ended` fires, so Cancel does not answer "still stopping" until the app
/// restarts. The end of a task never takes off a newer task of the same group.
#[test]
fn a_task_that_panics_still_ends() {
    let manager = Arc::new(DownloadManager::default());
    let ended = CancellationToken::new();
    manager.running.lock().unwrap().insert(
        "g".into(),
        Running {
            token: CancellationToken::new(),
            paused: false,
            ended: ended.clone(),
            id: 7,
        },
    );
    manager
        .live
        .lock()
        .unwrap()
        .insert("g".into(), Live::default());
    let end = TaskEnd::new(manager.clone(), "g".into(), 7, ended.clone());
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _end = end;
        panic!("a bug in a download task");
    }));
    assert!(panicked.is_err());
    assert!(!manager.is_running("g"));
    assert!(ended.is_cancelled());
    assert!(!manager.live.lock().unwrap().contains_key("g"));

    let (newer, _) = fake_task(&manager, "g");
    drop(TaskEnd::new(
        manager.clone(),
        "g".into(),
        7,
        CancellationToken::new(),
    ));
    assert!(manager.is_running("g"), "the newer task keeps its entry");
    assert!(!newer.is_cancelled());
}

/// P6b round 2 (verification item 9, Windows): `dunce` keeps the verbatim prefix for paths
/// over 260 characters, so a long written file and a short models folder (or the other way
/// round) still compare; elsewhere only `/` separates, so a backslash in a name is no way
/// out of the folder.
#[test]
fn a_long_windows_path_is_inside_its_folder() {
    for (file, root) in [
        (r"\\?\C:\Users\me\models\a\b.gguf", r"C:\Users\me\models"),
        (r"C:\Users\me\models\a\b.gguf", r"\\?\C:\Users\me\models"),
        (r"\\?\C:\Users\me\models\b.gguf", r"\\?\C:\Users\me\models\"),
        (
            r"\\?\UNC\server\share\models\b.gguf",
            r"\\server\share\models",
        ),
        (
            r"\\server\share\models\b.gguf",
            r"\\?\UNC\server\share\models",
        ),
        (r"C:\b.gguf", r"C:\"),
    ] {
        assert!(inside_by(file, root, true), "{file} in {root}");
    }
    for (file, root) in [
        (r"\\?\C:\Users\me\models-old\b.gguf", r"C:\Users\me\models"),
        (r"C:\Users\me\other\b.gguf", r"\\?\C:\Users\me\models"),
        (
            r"\\?\UNC\server\share\other\b.gguf",
            r"\\server\share\models",
        ),
    ] {
        assert!(!inside_by(file, root, true), "{file} not in {root}");
    }
    assert!(inside_by(
        "/home/me/models/a/b.gguf",
        "/home/me/models",
        false
    ));
    assert!(inside_by(
        "/home/me/models/b.gguf",
        "/home/me/models/",
        false
    ));
    assert!(inside_by("/b.gguf", "/", false));
    assert!(!inside_by(
        "/home/me/models\\evil/b.gguf",
        "/home/me/models",
        false
    ));
    assert!(!inside_by(
        "/home/me/models-old/b.gguf",
        "/home/me/models",
        false
    ));
}

// ---- 0.1.0 Studio: picture and video models ---------------------------------------------

/// A model download's metadata.
fn meta() -> GroupMeta {
    group_meta(None)
}

/// A picture model's group with a part per `(repo, path, revision)`: the first is the
/// diffusion model, then the text encoder, then the decoder.
fn group_with(parts: &[(&str, &str, String)]) -> GenGroup {
    let roles = ["diffusion", "llm", "vae"];
    GenGroup {
        gen_model_id: "flux2-klein-4b-q4".into(),
        catalog_id: Some("flux2-klein-4b-q4".into()),
        name: "FLUX.2 klein 4B".into(),
        kind: "image".into(),
        family: "flux2-klein-4b".into(),
        source: "catalog".into(),
        parts: parts
            .iter()
            .zip(roles.iter().cycle())
            .zip(1u64..)
            .map(|(((repo, path, revision), role), n)| GenGroupPart {
                role: (*role).into(),
                repo: (*repo).into(),
                revision: revision.clone(),
                path: (*path).into(),
                size: 1_000 * n,
                sha256: format!("{n:x}").repeat(64),
                license: "apache-2.0".into(),
                folder: None,
                local: None,
                present: None,
            })
            .collect(),
        recipe_id: None,
        untested: false,
    }
}

/// FLUX.2 klein's three parts, from three repositories at three revisions. The encoder and
/// the decoder have the same file name in their repositories, as two repositories may.
fn klein() -> GenGroup {
    group_with(&[
        (
            "leejet/FLUX.2-klein-4B-GGUF",
            "flux-2-klein-4b-Q4_0.gguf",
            "a".repeat(40),
        ),
        ("unsloth/Qwen3-4B-GGUF", "model.gguf", "b".repeat(40)),
        ("Comfy-Org/Flux-2-Klein-4B", "model.gguf", "d".repeat(40)),
    ])
}

/// The group's row for `part`, written to its place in `models` with `status`.
fn part_row(models: &Path, part: &GenGroupPart, status: DownloadStatus) -> store::Download {
    let dest = models::download::destination(models, &part.repo, &part.path).unwrap();
    store::Download {
        repo: part.repo.clone(),
        file: part.path.clone(),
        sha256: part.sha256.clone(),
        ..row("g", &dest, part.size, status)
    }
}

/// The downloads table has no commit column: each part of a picture or video model is
/// fetched at its own revision, and every other row at its group's.
#[test]
fn generator_parts_download_at_their_own_revisions() {
    let meta = GroupMeta {
        commit: "c".repeat(40),
        generator: Some(group_with(&[(
            "unsloth/Qwen3-4B-GGUF",
            "q.gguf",
            "a".repeat(40),
        )])),
        ..meta()
    };
    assert_eq!(
        row_commit(&meta, "unsloth/Qwen3-4B-GGUF", "q.gguf"),
        "a".repeat(40)
    );
    assert_eq!(
        row_commit(
            &GroupMeta {
                generator: None,
                ..meta.clone()
            },
            "unsloth/Qwen3-4B-GGUF",
            "q.gguf"
        ),
        "c".repeat(40)
    );
    // A file of another repository with the same name is not that part.
    assert_eq!(
        row_commit(&meta, "someone/Qwen3-4B-GGUF", "q.gguf"),
        "c".repeat(40)
    );
}

/// A picture or video model joins Studio only when every part finished with its pinned
/// SHA-256; each part is recorded with its own file on disk, found by its repository and
/// path (two repositories may hold files of the same name).
#[test]
fn a_generator_group_registers_only_when_every_part_is_verified() {
    let models = Path::new("/m");
    let group = klein();
    let meta = GroupMeta {
        generator: Some(group.clone()),
        ..meta()
    };
    let rows = |statuses: [DownloadStatus; 3]| -> Vec<store::Download> {
        group
            .parts
            .iter()
            .zip(statuses)
            .map(|(p, s)| part_row(models, p, s))
            .collect()
    };
    let incomplete = |rows: &[store::Download]| {
        let e = gen_model_from(&meta, rows).unwrap_err();
        assert_eq!(
            (e.code.as_str(), e.message.as_str()),
            (
                "studio_model_incomplete",
                "A part of this model is not downloaded yet."
            )
        );
    };
    incomplete(&rows([S::Verifying, S::Verifying, S::Downloading]));
    incomplete(&rows([S::Verifying, S::Paused, S::Verifying]));
    incomplete(&rows([S::Verifying, S::Verifying, S::Verifying])[..2]);
    let mut unchecked = rows([S::Verifying, S::Verifying, S::Verifying]);
    unchecked[1].sha256 = String::new();
    incomplete(&unchecked);
    let mut other = rows([S::Verifying, S::Verifying, S::Verifying]);
    other[2].sha256 = "f".repeat(64);
    incomplete(&other);

    let new = gen_model_from(&meta, &rows([S::Verifying, S::Completed, S::Verifying])).unwrap();
    let dest = |p: &GenGroupPart| {
        models::download::destination(models, &p.repo, &p.path)
            .unwrap()
            .display()
            .to_string()
    };
    assert_eq!(
        (
            new.id.as_str(),
            new.catalog_id.as_deref(),
            new.name.as_str(),
            new.kind.as_str(),
            new.family.as_str(),
            new.recipe_id.as_deref(),
            new.size_bytes,
            new.source,
        ),
        (
            "flux2-klein-4b-q4",
            Some("flux2-klein-4b-q4"),
            "FLUX.2 klein 4B",
            "image",
            "flux2-klein-4b",
            Some("flux2-klein-4b"),
            6_000,
            store::GenSource::Catalog,
        )
    );
    let parts = new.parts.as_array().unwrap();
    assert_eq!(parts.len(), 3);
    for (saved, part) in parts.iter().zip(&group.parts) {
        assert_eq!(saved["file"], dest(part), "{part:?}");
        assert_eq!(saved["revision"], part.revision.as_str());
        assert_eq!(saved["sha256"], part.sha256.as_str());
        assert_eq!(saved["role"], part.role.as_str());
        assert_eq!(saved["license"], "apache-2.0");
    }
    assert_ne!(
        parts[1]["file"], parts[2]["file"],
        "same name, two repositories"
    );

    // A searched model has no catalog entry.
    let searched = GroupMeta {
        generator: Some(GenGroup {
            catalog_id: None,
            source: "search".into(),
            ..group.clone()
        }),
        ..meta.clone()
    };
    let new = gen_model_from(&searched, &rows([S::Verifying; 3])).unwrap();
    assert_eq!(
        (new.catalog_id, new.recipe_id.as_deref(), new.source),
        (None, Some("flux2-klein-4b"), store::GenSource::Search)
    );
    // A family this build does not know has no recipe (registering it is refused).
    let unknown = GroupMeta {
        generator: Some(GenGroup {
            family: "a-later-family".into(),
            ..group.clone()
        }),
        ..meta.clone()
    };
    assert_eq!(
        gen_model_from(&unknown, &rows([S::Verifying; 3]))
            .unwrap()
            .recipe_id,
        None
    );
    assert_eq!(
        gen_model_from(&group_meta(None), &[]).unwrap_err().code,
        "internal"
    );
}

/// A group saved before 0.1.0 has no picture or video model, and a group without one
/// leaves the field out of its JSON.
#[test]
fn groups_saved_before_this_version_still_read() {
    let old: GroupMeta = serde_json::from_value(serde_json::json!({
        "repo": "example-quants/Sample-7B-GGUF",
        "commit": "4444444444444444444444444444444444444444",
        "label": "Q4_K_M",
        "modelFiles": ["Sample-7B-Q4_K_M.gguf"],
        "projector": null,
        "catalogId": null
    }))
    .unwrap();
    assert_eq!(old.generator, None);
    assert!(
        serde_json::to_value(&old)
            .unwrap()
            .get("generator")
            .is_none()
    );
    let new = GroupMeta {
        generator: Some(klein()),
        ..old
    };
    let json = serde_json::to_value(&new).unwrap();
    assert_eq!(json["generator"]["genModelId"], "flux2-klein-4b-q4");
    assert_eq!(json["generator"]["parts"][1]["revision"], "b".repeat(40));
    let back: GroupMeta = serde_json::from_value(json).unwrap();
    assert_eq!(back.generator, Some(klein()));
}

/// The bug this prevents: a chat download of Qwen3-4B (FLUX.2 klein's text encoder) joined
/// a running klein download that writes the same file, and so never reached Installed. A
/// download joins only one of the same model.
#[test]
fn a_chat_download_never_joins_a_picture_model_download() {
    let models = Path::new("/m");
    let group = klein();
    let klein_meta = GroupMeta {
        generator: Some(group.clone()),
        ..meta()
    };
    let rows: Vec<store::Download> = group
        .parts
        .iter()
        .map(|p| store::Download {
            group_id: "klein".into(),
            ..part_row(models, p, S::Downloading)
        })
        .collect();
    let dests: Vec<String> = rows.iter().map(|r| r.dest_path.clone()).collect();
    let encoder = [dests[1].clone()];
    let metas = [("klein", klein_meta.clone())];
    assert_eq!(
        plan(&meta(), &encoder, &rows, &metas, &["klein"]),
        Start::Busy { running: true }
    );
    assert_eq!(
        plan(&klein_meta, &dests, &rows, &metas, &["klein"]),
        Start::Join("klein".into())
    );
}

/// Downloads labels a picture or video model's group by what it makes, and the group says
/// which installed model it downloads (Get models shows its progress on that row).
#[tokio::test]
async fn a_picture_or_video_models_download_says_what_it_makes() {
    let dir = Scratch::new();
    let store = store::Store::open_in_memory().unwrap();
    let manager = DownloadManager::default();
    recorded(
        &store,
        "chat",
        &dir.path().join("m.gguf"),
        100,
        S::Downloading,
    )
    .await;
    recorded(
        &store,
        "clip",
        &dir.path().join("v.gguf"),
        100,
        S::Downloading,
    )
    .await;
    store.set_setting(&meta_key("chat"), &meta()).await.unwrap();
    let video = GroupMeta {
        generator: Some(GenGroup {
            kind: "video".into(),
            ..klein()
        }),
        ..meta()
    };
    store.set_setting(&meta_key("clip"), &video).await.unwrap();
    let chat = manager.group_dto(&store, "chat").await.unwrap().unwrap();
    let clip = manager.group_dto(&store, "clip").await.unwrap().unwrap();
    assert_eq!(chat.generator_kind, None);
    assert_eq!(clip.generator_kind.as_deref(), Some("video"));
    assert_eq!(
        serde_json::to_value(&clip).unwrap()["generatorKind"],
        "video"
    );
    assert_eq!(
        serde_json::to_value(&chat).unwrap()["generatorKind"],
        serde_json::Value::Null
    );
    assert_eq!(chat.gen_model_id, None);
    assert_eq!(clip.gen_model_id.as_deref(), Some("flux2-klein-4b-q4"));
    assert_eq!(
        serde_json::to_value(&clip).unwrap()["genModelId"],
        "flux2-klein-4b-q4"
    );
    assert_eq!(
        serde_json::to_value(&chat).unwrap()["genModelId"],
        serde_json::Value::Null
    );
}

#[tokio::test]
async fn a_standalone_file_keeps_its_destination_across_a_restart() {
    let dir = Scratch::new();
    let path = dir.path().join("weights.gguf");
    let store = store::Store::open_in_memory().unwrap();
    recorded(&store, "raw", &path, 100, S::Completed).await;
    let meta = GroupMeta {
        file_only: true,
        ..meta()
    };
    store.set_setting(&meta_key("raw"), &meta).await.unwrap();
    let group = DownloadManager::default()
        .group_dto(&store, "raw")
        .await
        .unwrap()
        .unwrap();
    let saved = group.saved_file.unwrap();
    assert_eq!(saved.commit, meta.commit);
    assert_eq!(saved.path, path.display().to_string());
    assert_eq!(group.status, "done");
    assert!(group.generator_kind.is_none() && group.gen_model_id.is_none());
}

/// 0.2.0 (Task S10): a LoRA's group says which LoRA it downloads, so a finished LoRA
/// download can be offered for use; any other group says none. A second download of the
/// same LoRA joins the first; another LoRA whose name meets the first's file never does.
/// Two upscalers of one file name in different folders of a repository read apart by their ids.
#[tokio::test]
async fn an_upscaler_group_says_which_upscaler_it_downloads() {
    let dir = Scratch::new();
    let store = store::Store::open_in_memory().unwrap();
    let manager = DownloadManager::default();
    for folder in ["a", "b"] {
        let file = dir.path().join(format!("@upscalers/o/r/{folder}/4x.pth"));
        recorded(&store, folder, &file, 100, S::Downloading).await;
        let upscaler = GroupMeta {
            label: "4x".into(),
            upscaler: Some(crate::studio::upscalers::UpscalerGroup {
                id: format!("hf:o/r:{folder}/4x.pth"),
                name: "4x".into(),
                scale: 4,
                repo: "o/r".into(),
                revision: "4".repeat(40),
                path: format!("{folder}/4x.pth"),
                size: 100,
                sha256: "ab".repeat(32),
            }),
            ..meta()
        };
        store
            .set_setting(&meta_key(folder), &upscaler)
            .await
            .unwrap();
        let shown = manager.group_dto(&store, folder).await.unwrap().unwrap();
        assert_eq!(
            serde_json::to_value(&shown).unwrap()["upscalerId"],
            format!("hf:o/r:{folder}/4x.pth")
        );
        assert_eq!((shown.lora_id, shown.gen_model_id), (None, None));
    }
    // Any other group says that it has none: left out, the page would go by the names.
    recorded(
        &store,
        "chat",
        &dir.path().join("m.gguf"),
        100,
        S::Downloading,
    )
    .await;
    store.set_setting(&meta_key("chat"), &meta()).await.unwrap();
    let chat = manager.group_dto(&store, "chat").await.unwrap().unwrap();
    assert_eq!(
        serde_json::to_value(&chat).unwrap().get("upscalerId"),
        Some(&serde_json::Value::Null)
    );
}

#[tokio::test]
async fn a_lora_group_says_which_lora_it_downloads() {
    let dir = Scratch::new();
    let store = store::Store::open_in_memory().unwrap();
    let manager = DownloadManager::default();
    let file = dir.path().join("@loras/o/r/x.safetensors");
    recorded(&store, "lora", &file, 100, S::Downloading).await;
    recorded(
        &store,
        "chat",
        &dir.path().join("m.gguf"),
        100,
        S::Downloading,
    )
    .await;
    let lora = GroupMeta {
        lora: Some(LoraGroup {
            id: "hf:o/r:x.safetensors".into(),
            name: "x".into(),
            rel_name: "o/r/x".into(),
            repo: "o/r".into(),
            revision: "4".repeat(40),
            path: "x.safetensors".into(),
            size: 100,
            sha256: "ab".repeat(32),
        }),
        ..meta()
    };
    store.set_setting(&meta_key("lora"), &lora).await.unwrap();
    store.set_setting(&meta_key("chat"), &meta()).await.unwrap();
    let shown = manager.group_dto(&store, "lora").await.unwrap().unwrap();
    let chat = manager.group_dto(&store, "chat").await.unwrap().unwrap();
    assert_eq!(shown.lora_id.as_deref(), Some("hf:o/r:x.safetensors"));
    assert_eq!(
        serde_json::to_value(&shown).unwrap()["loraId"],
        "hf:o/r:x.safetensors"
    );
    assert!(shown.gen_model_id.is_none() && shown.generator_kind.is_none());
    assert_eq!(chat.lora_id, None);
    assert_eq!(
        serde_json::to_value(&chat).unwrap()["loraId"],
        serde_json::Value::Null
    );

    let rows = store.list_downloads(Some("lora".into())).await.unwrap();
    let metas = [("lora", lora.clone())];
    assert_eq!(
        plan(&lora, &[&file], &rows, &metas, &["lora"]),
        Start::Join("lora".into())
    );
    let sft = GroupMeta {
        lora: lora.lora.clone().map(|l| LoraGroup {
            id: "hf:o/r:x.sft".into(),
            path: "x.sft".into(),
            ..l
        }),
        ..meta()
    };
    assert_eq!(
        plan(&sft, &[&file], &rows, &metas, &["lora"]),
        Start::Busy { running: true }
    );

    // Its refusals and its download's failures call it a LoRA (ruling S10-lora-words).
    assert_eq!(Fetching::of(&lora), Fetching::Lora);
    assert_eq!(Fetching::of(&meta()), Fetching::Model);
    assert_eq!(
        Fetching::of(&group_meta(Some(dir.path()))),
        Fetching::ImageFile
    );
    use models::download::DownloadError as D;
    use models::hf::HfError as H;
    let shown = |e: &D, what| {
        let e = download_error_for(e, what);
        (e.code, e.message, e.next_step)
    };
    assert_eq!(
        shown(&D::Hub(H::NeedsToken), Fetching::Lora),
        (
            "hf_needs_token".into(),
            "This LoRA is gated.".into(),
            "Add a Hugging Face token in Settings → Hugging Face, then resume the download.".into()
        )
    );
    assert_eq!(
        shown(&D::Hub(H::NeedsToken), Fetching::Model),
        (
            "hf_needs_token".into(),
            "This model is gated.".into(),
            "Add a Hugging Face token in Settings → Hugging Face, then resume the download.".into()
        )
    );
    assert_eq!(
        shown(&D::Hub(H::NeedsTerms), Fetching::Lora).1,
        "You have not accepted this LoRA's terms."
    );
    assert_eq!(
        shown(&D::ChangedUpstream, Fetching::Lora).2,
        "Open the repository again and start a new download."
    );
    for e in [
        D::Hub(H::NeedsToken),
        D::Hub(H::NeedsTerms),
        D::ChangedUpstream,
        D::DiskFull,
    ] {
        let (_, message, next_step) = shown(&e, Fetching::Lora);
        for text in [message, next_step] {
            let text = text.to_lowercase().replace("models folder", "");
            assert!(!text.contains("model"), "{e:?}: {text}");
        }
        assert_eq!(
            shown(&e, Fetching::Model),
            {
                let e = download_error_to_app(&e);
                (e.code, e.message, e.next_step)
            },
            "a model's download keeps its words"
        );
    }
}

/// No recommended model's download is refused as another model: each recommended entry
/// whose diffusion file had its tensor table recorded (the fixtures' README in
/// crates/models/tests/fixtures/gguf/ names each table's repository, revision and file) is
/// detected as a model its recipe runs, by the check `register_gen_model` makes. An entry
/// whose file was recorded at another revision fails: its table is recorded again.
#[test]
fn every_recommended_diffusion_file_is_its_own_family() {
    use models::gguf::testing::{diffusion_gguf, shapes};
    let readme = include_str!("../../../crates/models/tests/fixtures/gguf/README.md");
    // `| `<fixture>` | <repo> @ <revision>, `<file>` … |`
    let recorded: Vec<(&str, &str, &str, &str)> = readme
        .lines()
        .filter_map(|line| {
            let (fixture, rest) = line.strip_prefix("| `")?.split_once("` | ")?;
            let (repo, rest) = rest.split_once(" @ ")?;
            let (revision, rest) = rest.split_once(", `")?;
            let (file, _) = rest.split_once('`')?;
            Some((fixture, repo, revision, file))
        })
        .collect();
    assert!(
        recorded.len() >= 5,
        "the README's table reads: {recorded:?}"
    );
    let catalog = models::gen_catalog::gen_catalog(
        &models::catalog::Catalog::bundled(),
        runtime::sd::lock::embedded().sd_cpp.build,
    );
    let dir = Scratch::new();
    let mut checked = Vec::new();
    for (id, entry) in &catalog.entries {
        let part = entry.diffusion();
        let Some(&(fixture, _, revision, _)) = recorded
            .iter()
            .find(|(_, repo, _, file)| *repo == part.repo && *file == part.path)
        else {
            continue;
        };
        assert_eq!(
            revision, part.revision,
            "{id}: its table was recorded at another revision; record it again"
        );
        assert!(!shapes(fixture).is_empty(), "{id}");
        let file = dir.path().join(format!("{id}.gguf"));
        std::fs::write(&file, diffusion_gguf(fixture)).unwrap();
        check_main_file(entry, &file).unwrap_or_else(|e| panic!("{id}: {e:?}"));
        checked.push(id.as_str());
    }
    assert!(
        !checked.is_empty(),
        "no recommended entry's diffusion file has a recorded table"
    );
}

/// The bundled catalog's entry `id`.
fn catalog_entry(id: &str) -> GenEntry {
    models::gen_catalog::gen_catalog(
        &models::catalog::Catalog::bundled(),
        runtime::sd::lock::embedded().sd_cpp.build,
    )
    .entries
    .remove(id)
    .unwrap()
}

/// The tiny model file of 0.1.x's recorded table `<name>-tensors.txt`, written in `dir`.
fn write_gguf_txt_fixture(dir: &Scratch, name: &str) -> PathBuf {
    let path = dir.path().join(format!("{name}.gguf"));
    std::fs::write(
        &path,
        models::gguf::testing::diffusion_gguf(&format!("{name}-tensors.txt")),
    )
    .unwrap();
    path
}

/// A `.safetensors` file at `path` whose header holds `tensors` (no data).
fn write_safetensors(path: &Path, tensors: &[(&str, Vec<u64>)]) {
    let header: serde_json::Map<String, serde_json::Value> = tensors
        .iter()
        .map(|(name, shape)| {
            let entry = serde_json::json!({"dtype": "F16", "shape": shape, "data_offsets": [0, 0]});
            ((*name).to_string(), entry)
        })
        .collect();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        path,
        models::sd::testing::safetensors(&serde_json::Value::Object(header)),
    )
    .unwrap();
}

/// An SDXL checkpoint without the middle block's attention and the output block 3.1's
/// second transformer block: the engine detects Segmind Vega (row 48).
fn sdxl_vega_names() -> Vec<(&'static str, Vec<u64>)> {
    vec![
        (
            "model.diffusion_model.input_blocks.0.0.weight",
            vec![320, 4, 3, 3],
        ),
        (
            "conditioner.embedders.1.model.token_embedding.weight",
            vec![49408, 1280],
        ),
        (
            "conditioner.embedders.0.transformer.text_model.embeddings.token_embedding.weight",
            vec![49408, 768],
        ),
    ]
}

/// A generic entry of `recipe_id` with one `model` part.
fn generic(recipe_id: &str, version: Option<models::sd::detect::SdVersion>) -> GenEntry {
    models::gen_catalog::generic_entry(GenericSpec {
        id: "local:x".into(),
        name: "x".into(),
        publisher: String::new(),
        recipe: models::sd::recipes::recipe(recipe_id).unwrap(),
        version,
        parts: Vec::new(),
        licenses: Default::default(),
        gate: GenGate {
            mode: GateMode::None,
            collects: Vec::new(),
        },
        untested: false,
    })
}

/// 0.1.x's family signatures are the engine's detection now: a file of the entry's family
/// passes and one of another family does not, and a generic entry takes any version its
/// recipe serves.
#[test]
fn the_01x_family_signature_check_now_uses_detection() {
    use models::sd::detect::SdVersion;
    let dir = Scratch::new();
    let klein = catalog_entry("flux2-klein-4b-q4");
    assert!(check_main_file(&klein, &write_gguf_txt_fixture(&dir, "klein4b")).is_ok());
    assert_eq!(
        check_main_file(&klein, &write_gguf_txt_fixture(&dir, "zimage"))
            .unwrap_err()
            .code,
        studio_errors::NOT_THAT_MODEL
    );
    // The 9B, of the same version, is told from the 4B by its width.
    assert_eq!(
        check_main_file(&klein, &write_gguf_txt_fixture(&dir, "klein9b"))
            .unwrap_err()
            .code,
        studio_errors::NOT_THAT_MODEL
    );
    let vega = dir.path().join("vega.safetensors");
    write_safetensors(&vega, &sdxl_vega_names());
    assert!(matches!(
        models::sd::inspect::inspect_local(&vega).unwrap().kind,
        FileKind::Model {
            version: SdVersion::SdxlVega,
            ..
        }
    ));
    let sdxl = generic("sdxl-checkpoint", Some(SdVersion::Sdxl));
    // sdxl-vega takes the sdxl-checkpoint recipe.
    assert!(check_main_file(&sdxl, &vega).is_ok());
    // A generic entry is not held to a name: any file of a version its recipe serves.
    let klein9b = generic("flux2-klein-4b", Some(SdVersion::Flux2Klein));
    assert!(check_main_file(&klein9b, &write_gguf_txt_fixture(&dir, "klein9b")).is_ok());
    for (name, why) in [
        ("klein4b", "another version"),
        ("qwen3-4b", "not a picture model"),
    ] {
        let e = check_main_file(&sdxl, &write_gguf_txt_fixture(&dir, name)).unwrap_err();
        assert_eq!(e.code, studio_errors::NOT_THAT_MODEL, "{why}");
    }
    // The details name the model type and the version by their names, never their ids.
    let e = check_main_file(&sdxl, &write_gguf_txt_fixture(&dir, "klein4b")).unwrap_err();
    assert_eq!(
        e.details,
        "expected a model for SDXL, the file is a FLUX.2 klein model"
    );
    let e = check_main_file(&klein, &write_gguf_txt_fixture(&dir, "klein9b")).unwrap_err();
    assert!(
        e.details
            .starts_with("expected a model for FLUX.2 Klein 4B, the file is one for "),
        "{}",
        e.details
    );
    assert!(!e.details.contains("flux2-klein"), "{}", e.details);
}

/// The recorded table of a model of each 0.1.x family (0.1.x's signature fixtures).
fn recorded_table(family: GenFamily) -> &'static str {
    match family {
        GenFamily::Flux2Klein4b => "klein4b",
        GenFamily::Flux3ImageKlein => "flux3-klein",
        GenFamily::ZImageTurbo => "zimage",
        GenFamily::Wan22Ti2v5b | GenFamily::Wan22Ti2v5bFast => "wan22-ti2v-5b",
        GenFamily::Wan21T2v1_3b => "wan21-t2v-1.3b",
    }
}

/// A searched file of `family` whose repository and name say nothing of it (found by its
/// `base_model` tag): its row as 0.1.2 installed it (schema 4's recipe by family) and the
/// finished download that makes it, its diffusion part beside the family's companions.
fn neutral_search(family: GenFamily) -> (store::GenModel, store::NewGenModel) {
    let catalog = models::gen_catalog::gen_catalog(
        &models::catalog::Catalog::bundled(),
        runtime::sd::lock::embedded().sd_cpp.build,
    );
    let record = &catalog.families[&family];
    let diffusion = serde_json::json!({
        "role": "diffusion", "repo": "someone/my-quants", "revision": "c".repeat(40),
        "path": "weights.gguf", "file": "/models/someone/my-quants/weights.gguf",
        "size": 4096, "sha256": "d".repeat(64), "license": record.upstream_license,
    });
    let companions = record.companions.iter().map(|p| {
        let mut v = serde_json::to_value(p).unwrap();
        v["file"] = format!("/models/{}/{}", p.repo, p.path).into();
        v
    });
    let parts = serde_json::Value::Array(std::iter::once(diffusion).chain(companions).collect());
    let family_word = serde_json::to_value(family)
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned();
    let new = store::NewGenModel {
        id: "hf:someone/my-quants:weights.gguf".into(),
        catalog_id: None,
        name: record.name.clone(),
        kind: "image".into(),
        family: family_word,
        recipe_id: Some(family.recipe_id().into()),
        parts,
        size_bytes: 4096,
        source: store::GenSource::Search,
    };
    let row = store::GenModel {
        id: new.id.clone(),
        catalog_id: None,
        name: new.name.clone(),
        kind: new.kind.clone(),
        family: new.family.clone(),
        recipe_id: new.recipe_id.clone(),
        parts: new.parts.clone(),
        size_bytes: new.size_bytes,
        source: new.source,
        added_at: 1,
    };
    (row, new)
}

/// Every 0.1.x family's model passes the check under a name that says nothing of it, both
/// as a finished download (`register_gen_model`'s entry) and as an installed row (each
/// run's): the name the matching reads is the family's recipe, so only the file's own facts
/// can disagree. A 9B klein is still refused for the 4B.
#[test]
fn every_01x_family_passes_with_its_recorded_table_under_a_neutral_name() {
    let dir = Scratch::new();
    let catalog = models::gen_catalog::gen_catalog(
        &models::catalog::Catalog::bundled(),
        runtime::sd::lock::embedded().sd_cpp.build,
    );
    for family in GenFamily::ALL {
        let file = write_gguf_txt_fixture(&dir, recorded_table(family));
        let (row, new) = neutral_search(family);
        let installed = crate::studio::local_models::entry_from_installed(&row, &catalog).unwrap();
        let downloaded = downloaded_entry(&new, false).unwrap();
        for entry in [&installed, &downloaded] {
            assert_eq!(
                (entry.family, entry.recipe.as_str()),
                (Some(family), family.recipe_id()),
                "{family:?}"
            );
            assert_eq!(entry.diffusion().path, "weights.gguf");
            check_main_file(entry, &file).unwrap_or_else(|e| panic!("{family:?}: {e:?}"));
        }
    }
    let (row, new) = neutral_search(GenFamily::Flux2Klein4b);
    let klein9b = write_gguf_txt_fixture(&dir, "klein9b");
    for entry in [
        crate::studio::local_models::entry_from_installed(&row, &catalog).unwrap(),
        downloaded_entry(&new, false).unwrap(),
    ] {
        assert_eq!(
            check_main_file(&entry, &klein9b).unwrap_err().code,
            studio_errors::NOT_THAT_MODEL
        );
    }
}

/// A Z-Image Turbo file from a repository that never says `turbo` (0.1.x recognised it by
/// its `base_model` tag) is still Z-Image Turbo: its download is added, and its 0.1.2 row
/// runs. Z-Image's default recipe is the base model's, and only the name tells them apart.
#[tokio::test]
async fn a_turbo_file_found_by_its_base_model_tag_is_z_image_turbo() {
    use models::gguf::testing::diffusion_gguf;
    let dir = Scratch::new();
    let zimage = write_gguf_txt_fixture(&dir, "zimage");
    let (row, _) = neutral_search(GenFamily::ZImageTurbo);
    let catalog = models::gen_catalog::gen_catalog(
        &models::catalog::Catalog::bundled(),
        runtime::sd::lock::embedded().sd_cpp.build,
    );
    let entry = crate::studio::local_models::entry_from_installed(&row, &catalog).unwrap();
    check_main_file(&entry, &zimage).unwrap();

    // Downloaded and registered: added, its files kept.
    let models = dir.path().join("models");
    let group = GenGroup {
        gen_model_id: "hf:someone/my-quants:weights.gguf".into(),
        catalog_id: None,
        name: "Z-Image Turbo".into(),
        kind: "image".into(),
        family: "z-image-turbo".into(),
        source: "search".into(),
        parts: vec![GenGroupPart {
            role: "diffusion".into(),
            repo: "someone/my-quants".into(),
            revision: "c".repeat(40),
            path: "weights.gguf".into(),
            size: 4096,
            sha256: "d".repeat(64),
            license: "apache-2.0".into(),
            folder: None,
            local: None,
            present: None,
        }],
        recipe_id: None,
        untested: false,
    };
    let meta = GroupMeta {
        generator: Some(group.clone()),
        ..meta()
    };
    let part = &group.parts[0];
    let dest = models::download::destination(&models, &part.repo, &part.path).unwrap();
    std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
    std::fs::write(&dest, diffusion_gguf("zimage-tensors.txt")).unwrap();
    let store = store::Store::open_in_memory().unwrap();
    let id = store
        .insert_download(NewDownload {
            group_id: "g".into(),
            repo: part.repo.clone(),
            file: part.path.clone(),
            url: String::new(),
            dest_path: dest.display().to_string(),
            size_bytes: part.size,
            sha256: part.sha256.clone(),
        })
        .await
        .unwrap();
    store
        .update_download(
            id,
            DownloadPatch {
                status: Some(S::Verifying),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    register_gen_model(&store, &models, "g", &meta, &|_| false)
        .await
        .unwrap();
    let added = store.list_gen_models().await.unwrap();
    assert_eq!(
        (added.len(), added[0].recipe_id.as_deref()),
        (1, Some("z-image-turbo"))
    );
    assert!(dest.exists());
}

/// An untested set-up takes any weights that read, never a pickle file or one that does
/// not read.
#[test]
fn an_untested_set_up_takes_any_readable_weights() {
    let dir = Scratch::new();
    let mut sdxl = generic("sdxl-checkpoint", None);
    let zimage = write_gguf_txt_fixture(&dir, "zimage");
    assert!(check_main_file(&sdxl, &zimage).is_err());
    sdxl.untested = true;
    assert!(check_main_file(&sdxl, &zimage).is_ok());
    assert!(check_main_file(&sdxl, &write_gguf_txt_fixture(&dir, "qwen3-4b")).is_ok());
    let pickle = dir.path().join("model.ckpt");
    std::fs::write(&pickle, b"PK").unwrap();
    assert!(check_main_file(&sdxl, &pickle).is_err());
    let junk = dir.path().join("junk.safetensors");
    std::fs::write(&junk, b"not a model").unwrap();
    assert!(check_main_file(&sdxl, &junk).is_err());
}

/// A diffusers folder's entry is checked by its folder, from the main part's file in it or
/// the folder itself.
#[test]
fn a_folder_entry_is_checked_by_its_folder() {
    use models::sd::testing::fixture;
    let dir = Scratch::new();
    let root = dir.path().join("sd 1.4 ü");
    for (name, inside) in [
        (
            "sd14-diffusers-unet",
            "unet/diffusion_pytorch_model.safetensors",
        ),
        (
            "sd14-diffusers-text-encoder",
            "text_encoder/model.safetensors",
        ),
    ] {
        let index = fixture(name);
        let tensors: Vec<(&str, Vec<u64>)> = index
            .tensors
            .iter()
            .map(|t| (t.name.as_str(), t.shape.clone()))
            .collect();
        write_safetensors(&root.join(inside), &tensors);
    }
    let mut sd1 = generic("sd1-checkpoint", Some(models::sd::detect::SdVersion::Sd1));
    let mut unet = models::gen_catalog::GenPart {
        role: GenRole::Model,
        repo: "CompVis/stable-diffusion-v1-4".into(),
        revision: "1".repeat(40),
        path: "unet/diffusion_pytorch_model.safetensors".into(),
        size: 1,
        sha256: "ab".repeat(32),
        license: String::new(),
        local: None,
        folder: Some("unet/diffusion_pytorch_model.safetensors".into()),
    };
    sd1.parts = vec![unet.clone()];
    let unet_file = root
        .join("unet")
        .join("diffusion_pytorch_model.safetensors");
    check_main_file(&sd1, &unet_file).unwrap();
    check_main_file(&sd1, &root).unwrap();
    // The UNet alone, read as a file, is not the folder's model.
    unet.folder = None;
    sd1.parts = vec![unet];
    assert!(check_main_file(&sd1, &unet_file).is_err());
    // Ledger S3 minor: a file not at its engine name in the folder (saved under its name
    // in the repository) is in no folder the engine reads: an error, never a guess at a
    // parent folder.
    let mut half = sd1.clone();
    half.parts[0].folder = Some("unet/diffusion_pytorch_model.safetensors".into());
    let fp16_name = root
        .join("unet")
        .join("diffusion_pytorch_model.fp16.safetensors");
    std::fs::copy(&unet_file, &fp16_name).unwrap();
    assert_eq!(
        check_main_file(&half, &fp16_name).unwrap_err().code,
        "internal"
    );
    let outside = dir.path().join("diffusion_pytorch_model.safetensors");
    std::fs::copy(&unet_file, &outside).unwrap();
    assert_eq!(
        check_main_file(&half, &outside).unwrap_err().code,
        "internal"
    );
    assert_eq!(
        folder_root(&unet_file, Some("unet/diffusion_pytorch_model.safetensors")).unwrap(),
        root
    );
    assert!(
        folder_root(&unet_file, None).is_err(),
        "a file with no folder name"
    );
    let sdxl = generic("sdxl-checkpoint", None);
    let mut sdxl_folder = sdxl.clone();
    sdxl_folder.parts = sd1.parts.clone();
    sdxl_folder.parts[0].folder = Some("unet/diffusion_pytorch_model.safetensors".into());
    assert!(
        check_main_file(&sdxl_folder, &unet_file).is_err(),
        "SD 1 is not SDXL"
    );
}

/// 0.2.0: a part already on this computer has no row: the model's row records the file it
/// found, as long as that file is still there with its size; a group saved before 0.2.0
/// (no recipe, no such parts) still reads, and a generic group's recipe is its own.
#[test]
fn a_part_already_here_is_recorded_without_a_row() {
    let dir = Scratch::new();
    let models = dir.path().join("models");
    let mut group = klein();
    let present = dir.path().join("another model's vae.safetensors");
    std::fs::write(&present, vec![0u8; 3_000]).unwrap();
    group.parts[2].present = Some(present.display().to_string());
    group.recipe_id = Some("flux2-klein-4b".into());
    group.family = "flux2-klein".into();
    group.untested = true;
    let meta = GroupMeta {
        generator: Some(group.clone()),
        ..meta()
    };
    let rows: Vec<store::Download> = group.parts[..2]
        .iter()
        .map(|p| part_row(&models, p, S::Verifying))
        .collect();
    let new = gen_model_from(&meta, &rows).unwrap();
    let parts = new.parts.as_array().unwrap();
    assert_eq!(parts[2]["file"], present.display().to_string().as_str());
    assert!(parts.iter().all(|p| p.get("present").is_none()));
    assert_eq!(
        (new.recipe_id.as_deref(), new.family.as_str()),
        (Some("flux2-klein-4b"), "flux2-klein")
    );
    let entry = downloaded_entry(&new, true).unwrap();
    assert_eq!(
        (entry.family, entry.recipe.as_str(), entry.untested),
        (None, "flux2-klein-4b", true)
    );
    assert_eq!(
        entry.version,
        Some(models::sd::detect::SdVersion::Flux2Klein)
    );
    // Gone, or of another size, meanwhile: the model is not complete.
    std::fs::write(&present, vec![0u8; 2_999]).unwrap();
    assert_eq!(
        gen_model_from(&meta, &rows).unwrap_err().code,
        "studio_model_incomplete"
    );
    std::fs::remove_file(&present).unwrap();
    assert_eq!(
        gen_model_from(&meta, &rows).unwrap_err().code,
        "studio_model_incomplete"
    );

    // A group 0.1.2 saved: no recipe, no folder, file or present field.
    let old: GenGroup = serde_json::from_value(serde_json::json!({
        "genModelId": "flux2-klein-4b-q4", "catalogId": "flux2-klein-4b-q4",
        "name": "FLUX.2 klein 4B", "kind": "image", "family": "flux2-klein-4b",
        "source": "catalog",
        "parts": [{"role": "diffusion", "repo": "o/r", "revision": "a".repeat(40),
                   "path": "f.gguf", "size": 1, "sha256": "b".repeat(64),
                   "license": "apache-2.0"}],
    }))
    .unwrap();
    assert_eq!((old.recipe_id, old.untested), (None, false));
    assert_eq!(
        (
            &old.parts[0].folder,
            &old.parts[0].local,
            &old.parts[0].present
        ),
        (&None, &None, &None)
    );
    let written = serde_json::to_value(&old.parts[0]).unwrap();
    for absent in ["folder", "local", "present"] {
        assert!(written.get(absent).is_none(), "{absent}");
    }
}

/// A file a picture or video model's download not finished yet found here and will use
/// is kept from deletion as the files it writes are; once it is done, neither is.
#[tokio::test]
async fn a_file_an_unfinished_download_will_use_counts_as_being_written() {
    let store = store::Store::open_in_memory().unwrap();
    let models = Path::new("/m");
    let mut group = klein();
    group.parts[2].present = Some("/m/elsewhere/vae.safetensors".into());
    let meta = GroupMeta {
        generator: Some(group.clone()),
        ..meta()
    };
    let files: Vec<(FileSpec, PathBuf)> = group.parts[..2]
        .iter()
        .map(|p| {
            let dest = models::download::destination(models, &p.repo, &p.path).unwrap();
            let spec = FileSpec {
                repo: p.repo.clone(),
                commit: p.revision.clone(),
                path: p.path.clone(),
                size: p.size,
                sha256: Some(p.sha256.clone()),
            };
            (spec, dest)
        })
        .collect();
    let g = insert_group(&store, &meta, &files).await.unwrap();
    let writing = files_being_written(&store, None).await.unwrap();
    assert!(writing.contains("/m/elsewhere/vae.safetensors"));
    assert_eq!(writing.len(), 3);
    assert!(
        files_being_written(&store, Some(&g))
            .await
            .unwrap()
            .is_empty()
    );
    set_all(&store, &g, S::Completed).await;
    assert!(files_being_written(&store, None).await.unwrap().is_empty());
}

/// S9 review, finding 3: a file a picture or video model's unfinished download will use
/// (`present`) is kept when another change replaces the row that used it, as a file it
/// writes would be, so that download still finds it whole; a file only the old row used
/// goes at once. Once the download is done and nothing uses the file, it goes too.
#[tokio::test]
async fn a_replaced_rows_file_an_unfinished_download_will_use_is_kept() {
    let store = store::Store::open_in_memory().unwrap();
    let scratch = crate::studio::test_support::Scratch::new();
    let models = scratch.path().join("models");
    let [main, only_old, present] =
        ["m.gguf", "clip.safetensors", "t5.safetensors"].map(|n| models.join("o/r").join(n));
    for f in [&main, &only_old, &present] {
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, b"x").unwrap();
    }
    let part = |role: &str, file: &Path| {
        serde_json::json!({"role": role, "repo": "o/r", "revision": "a".repeat(40),
            "path": file.file_name().unwrap().to_string_lossy(), "size": 1,
            "sha256": "b".repeat(64), "license": "apache-2.0",
            "file": file.display().to_string()})
    };
    let id = "hf:o/r:m.gguf";
    let row = |parts: Vec<serde_json::Value>| store::NewGenModel {
        id: id.into(),
        catalog_id: None,
        name: "m".into(),
        kind: "image".into(),
        family: "flux".into(),
        recipe_id: Some("flux1-dev".into()),
        parts: serde_json::Value::Array(parts),
        size_bytes: 3,
        source: store::GenSource::Search,
    };
    let old = vec![
        part("diffusion", &main),
        part("clip-l", &only_old),
        part("t5xxl", &present),
    ];
    store.insert_gen_model(row(old)).await.unwrap();
    // An unfinished set-up download of the same model that counts on the T5 file.
    let mut group = klein();
    group.gen_model_id = id.into();
    group.parts[2].present = Some(present.display().to_string());
    let meta = GroupMeta {
        generator: Some(group.clone()),
        ..meta()
    };
    let files: Vec<(FileSpec, PathBuf)> = group.parts[..2]
        .iter()
        .map(|p| {
            let dest = models::download::destination(&models, &p.repo, &p.path).unwrap();
            let spec = FileSpec {
                repo: p.repo.clone(),
                commit: p.revision.clone(),
                path: p.path.clone(),
                size: p.size,
                sha256: Some(p.sha256.clone()),
            };
            (spec, dest)
        })
        .collect();
    let g = insert_group(&store, &meta, &files).await.unwrap();
    assert!(gen_model_downloading(&store, id).await.unwrap());
    assert!(
        !gen_model_downloading(&store, "hf:o/r:other.gguf")
            .await
            .unwrap()
    );
    // Another change replaces the row first, without the CLIP and T5 files.
    let never = |_: &str| false;
    insert_replacing(
        &store,
        &models,
        row(vec![part("diffusion", &main)]),
        None,
        &never,
    )
    .await
    .unwrap();
    assert!(!only_old.exists() && present.exists());
    set_all(&store, &g, S::Completed).await;
    assert!(!gen_model_downloading(&store, id).await.unwrap());
    let removed = crate::studio::local_models::remove_kept_files(&store, &models, &never, None)
        .await
        .unwrap();
    assert_eq!(removed, std::slice::from_ref(&present));
    assert!(!present.exists() && main.exists());
}

/// What `files_being_written` gives guards deleting, so an unfinished group whose
/// metadata does not read is an error, never a group that uses nothing; a group with no
/// metadata at all (a chat download from before) uses only its rows' files.
#[tokio::test]
async fn a_group_whose_metadata_does_not_read_keeps_deleting_from_guessing() {
    let store = store::Store::open_in_memory().unwrap();
    let (spec, dest) = file(Path::new("/m/a/b.gguf"), 10);
    let g = insert_group(&store, &meta(), &[(spec, dest)])
        .await
        .unwrap();
    store
        .set_setting(&meta_key(&g), &serde_json::json!({"not": "a group"}))
        .await
        .unwrap();
    assert!(files_being_written(&store, None).await.is_err());
    // Not asked about that group: its metadata is not read.
    assert!(
        files_being_written(&store, Some(&g))
            .await
            .unwrap()
            .is_empty()
    );
    store.delete_setting(&meta_key(&g)).await.unwrap();
    assert_eq!(
        files_being_written(&store, None).await.unwrap(),
        BTreeSet::from(["/m/a/b.gguf".to_owned()])
    );
}

/// A finished download of a family this build does not know adds nothing.
#[test]
fn a_download_of_an_unknown_family_has_no_entry() {
    let new = store::NewGenModel {
        id: "hf:o/r:x.gguf".into(),
        catalog_id: None,
        name: "x".into(),
        kind: "image".into(),
        family: "sd3.5-medium".into(),
        recipe_id: None,
        parts: serde_json::json!([]),
        size_bytes: 0,
        source: store::GenSource::Search,
    };
    assert_eq!(
        downloaded_entry(&new, false).unwrap_err().code,
        "studio_not_supported_yet"
    );
}

/// A downloaded diffusion file is checked by its own header before it is added: a FLUX.2
/// klein 9B named like the 4B is refused, nothing is added, and the diffusion file goes
/// with the files the download wrote (no other model uses them), while a part it found
/// already in place stays.
#[tokio::test]
async fn a_searched_file_that_is_another_model_is_not_added() {
    use models::gguf::testing::diffusion_gguf;
    let dir = Scratch::new();
    let models = dir.path().join("models");
    let group = group_with(&[
        (
            "someone/FLUX.2-klein-4B-GGUF",
            "flux-2-klein-4b-Q8_0.gguf",
            "a".repeat(40),
        ),
        (
            "unsloth/Qwen3-4B-GGUF",
            "Qwen3-4B-Q4_K_M.gguf",
            "b".repeat(40),
        ),
        (
            "Comfy-Org/Flux-2-Klein-4B",
            "split_files/vae/flux2-vae.safetensors",
            "d".repeat(40),
        ),
    ]);
    let group = GenGroup {
        gen_model_id: "hf:someone/FLUX.2-klein-4B-GGUF:flux-2-klein-4b-Q8_0.gguf".into(),
        catalog_id: None,
        source: "search".into(),
        ..group
    };
    let meta = GroupMeta {
        generator: Some(group.clone()),
        ..meta()
    };
    let dests: Vec<PathBuf> = group
        .parts
        .iter()
        .map(|p| models::download::destination(&models, &p.repo, &p.path).unwrap())
        .collect();
    let write = |dest: &Path, bytes: &[u8]| {
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::write(dest, bytes).unwrap();
    };

    let diffusion = &dests[0];
    let entry = downloaded_entry(
        &store::NewGenModel {
            id: group.gen_model_id.clone(),
            catalog_id: None,
            name: group.name.clone(),
            kind: group.kind.clone(),
            family: group.family.clone(),
            recipe_id: Some("flux2-klein-4b".into()),
            parts: serde_json::to_value(&group.parts).unwrap(),
            size_bytes: 0,
            source: store::GenSource::Search,
        },
        false,
    )
    .unwrap();
    assert_eq!(
        (entry.family, entry.recipe.as_str(), entry.untested),
        (Some(GenFamily::Flux2Klein4b), "flux2-klein-4b", false)
    );
    assert_eq!(entry.diffusion().path, "flux-2-klein-4b-Q8_0.gguf");
    write(diffusion, &diffusion_gguf("klein9b-tensors.txt"));
    assert_eq!(
        check_main_file(&entry, diffusion).unwrap_err().code,
        "studio_not_that_model"
    );
    write(diffusion, b"not a model");
    assert_eq!(
        check_main_file(&entry, diffusion).unwrap_err().code,
        "studio_not_that_model",
        "a header that does not read"
    );
    write(diffusion, &diffusion_gguf("klein4b-tensors.txt"));
    check_main_file(&entry, diffusion).unwrap();
    write(&dests[2], b"safetensors bytes");
    assert_eq!(
        check_main_file(&entry, &dests[2]).unwrap_err().code,
        "studio_not_that_model",
        "a .safetensors model file is read too"
    );

    // Registering the download with the 9B file adds nothing and removes its files.
    let store = store::Store::open_in_memory().unwrap();
    for (part, dest) in group.parts.iter().zip(&dests) {
        let id = store
            .insert_download(NewDownload {
                group_id: "g".into(),
                repo: part.repo.clone(),
                file: part.path.clone(),
                url: String::new(),
                dest_path: dest.display().to_string(),
                size_bytes: part.size,
                sha256: part.sha256.clone(),
            })
            .await
            .unwrap();
        store
            .update_download(
                id,
                DownloadPatch {
                    status: Some(S::Verifying),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
    }
    write(diffusion, &diffusion_gguf("klein9b-tensors.txt"));
    write(&dests[1], b"encoder");
    // The download wrote the encoder; the decoder was already in place (written above),
    // so the download only checked it.
    note_written(&store, "g", &dests[1].display().to_string())
        .await
        .unwrap();
    let e = register_gen_model(&store, &models, "g", &meta, &|_| false)
        .await
        .unwrap_err();
    assert_eq!(e.code, "studio_not_that_model");
    assert!(store.list_gen_models().await.unwrap().is_empty());
    assert!(!diffusion.exists(), "the file that is another model goes");
    assert!(!dests[1].exists(), "the file the download wrote goes");
    assert!(dests[2].exists(), "the part found in place stays");
    assert!(
        !models.join("someone").exists() && !models.join("unsloth").exists(),
        "and their empty folders"
    );
    assert!(models.exists(), "never the models folder");

    // The 4B file is added, with every part.
    for (dest, bytes) in dests.iter().zip([
        diffusion_gguf("klein4b-tensors.txt"),
        b"encoder".to_vec(),
        b"decoder".to_vec(),
    ]) {
        write(dest, &bytes);
    }
    register_gen_model(&store, &models, "g", &meta, &|_| false)
        .await
        .unwrap();
    let added = store.list_gen_models().await.unwrap();
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].id, group.gen_model_id);
    assert_eq!(added[0].parts.as_array().unwrap().len(), 3);
    assert!(dests.iter().all(|d| d.exists()));
}

// ---- 0.3.0 (F5): room on the disk before a download starts ---------------------------

const GB: u64 = 1_000_000_000;

/// A disk's free space for a test: `bytes` on every volume (`None`: the system does not
/// say).
fn free_is(bytes: Option<u64>) -> impl Fn(&Path) -> Option<u64> + Send + Sync {
    move |_| bytes
}

/// A disk of one volume, `D:`, with `free` free and the models folder at `models_dir`.
fn on_d<'a>(
    free: &'a (dyn Fn(&Path) -> Option<u64> + Send + Sync),
    models_dir: &'a Path,
) -> Disk<'a> {
    Disk {
        free,
        volume: &|_| Some("D:".into()),
        models_dir,
    }
}

/// How a refusal names the volume of [`on_d`] whose models folder is `models_dir`.
fn place_on_d(models_dir: &Path) -> String {
    if cfg!(windows) {
        "D:".into()
    } else {
        models_dir.display().to_string()
    }
}

/// The new group a download was recorded as.
fn new_group(recorded: Recorded) -> String {
    match recorded {
        Recorded::New(group) => group,
        other => panic!("a new download, not {other:?}"),
    }
}

/// Leaves the partial file of a download of `spec` to `dest` that stopped after `bytes`
/// bytes, as `models::download` keeps it (the file, and beside it what it belongs to).
fn partial(dest: &Path, spec: &FileSpec, bytes: usize) {
    std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
    let part = format!("{}.part", dest.display());
    std::fs::write(&part, vec![0u8; bytes]).unwrap();
    let belongs_to = serde_json::json!({
        "repo": spec.repo,
        "path": spec.path,
        "commit": spec.commit,
        "size": spec.size,
        "sha256": spec.sha256,
    });
    std::fs::write(format!("{part}.json"), belongs_to.to_string()).unwrap();
}

/// The bug (0.3.0 bug hunt M4): a chat model's download was never checked against the
/// room on the disk, so a 40 GB model started on a disk with less free and failed near
/// its end. Now it is refused before anything is recorded, in words that say what it
/// needs and what is free where; it starts once it fits with 1 GiB to spare.
#[tokio::test]
async fn a_download_that_will_not_fit_is_refused_before_it_is_recorded() {
    assert_eq!(SPACE_MARGIN_BYTES, 1_073_741_824);
    let dir = Scratch::new();
    let folder = dir.path().join("example-quants/Sample-7B-GGUF");
    let files = vec![
        file(&folder.join("Sample-7B-Q8_0.gguf"), 40 * GB),
        file(&folder.join("mmproj-Sample-F16.gguf"), GB),
    ];
    let store = store::Store::open_in_memory().unwrap();
    let manager = DownloadManager::default();
    let meta = group_meta(None);
    let fits = 41 * GB + SPACE_MARGIN_BYTES;

    let free = free_is(Some(fits - 1));
    let err = manager
        .record_on(&store, &on_d(&free, dir.path()), &meta, &files)
        .await
        .unwrap_err();
    assert_eq!(
        (err.code.as_str(), err.message, err.next_step.as_str()),
        (
            "disk_full",
            format!(
                "Not enough disk space: this needs 42.1 GB and 42.0 GB is free on {}.",
                place_on_d(dir.path())
            ),
            "Free some space, then try again."
        )
    );
    assert!(
        store.list_downloads(None).await.unwrap().is_empty(),
        "nothing is recorded"
    );

    let free = free_is(Some(fits));
    let recorded = manager
        .record_on(&store, &on_d(&free, dir.path()), &meta, &files)
        .await
        .unwrap();
    assert!(matches!(recorded, Recorded::New(_)), "{recorded:?}");
}

/// Only the bytes still to fetch must fit: a file already there whole is checked, not
/// fetched, and a partial file is gone on from. A partial file of another revision is
/// not (that fetch starts again), and a whole file with no published checksum cannot be
/// checked, so it is fetched again. A download with nothing left to fetch is never
/// refused, however full the disk.
#[tokio::test]
async fn only_the_bytes_still_to_fetch_must_fit() {
    let dir = Scratch::new();
    let (spec, dest) = file(&dir.path().join("Sample-7B-Q4_K_M.gguf"), 3000);
    assert_eq!(bytes_to_fetch(&spec, &dest), 3000, "nothing there yet");
    partial(&dest, &spec, 1000);
    assert_eq!(bytes_to_fetch(&spec, &dest), 2000, "a partial file");
    let newer = FileSpec {
        commit: "5".repeat(40),
        ..spec.clone()
    };
    assert_eq!(
        bytes_to_fetch(&newer, &dest),
        3000,
        "a partial file of another revision"
    );
    let no_size = FileSpec {
        size: 0,
        ..spec.clone()
    };
    assert_eq!(
        bytes_to_fetch(&no_size, &dir.path().join("Sample-7B-Q2_K.gguf")),
        0,
        "a size Hugging Face did not give adds nothing"
    );
    let (whole_spec, whole) = file(&dir.path().join("Sample-7B-Q8_0.gguf"), 100);
    std::fs::write(&whole, vec![0u8; 100]).unwrap();
    assert_eq!(
        bytes_to_fetch(&whole_spec, &whole),
        0,
        "whole: only checked"
    );
    let unchecked = FileSpec {
        sha256: None,
        ..whole_spec.clone()
    };
    assert_eq!(
        bytes_to_fetch(&unchecked, &whole),
        100,
        "no checksum to check it by: fetched again"
    );

    // A download of the three: 0 + 2000 + 500 bytes to fetch.
    let files = vec![
        (whole_spec.clone(), whole.clone()),
        (spec, dest),
        file(&dir.path().join("mmproj-Sample-F16.gguf"), 500),
    ];
    let store = store::Store::open_in_memory().unwrap();
    let manager = DownloadManager::default();
    let meta = group_meta(None);
    let free = free_is(Some(2500 + SPACE_MARGIN_BYTES - 1));
    let err = manager
        .record_on(&store, &on_d(&free, dir.path()), &meta, &files)
        .await
        .unwrap_err();
    assert_eq!(err.code, "disk_full");
    let free = free_is(Some(2500 + SPACE_MARGIN_BYTES));
    manager
        .record_on(&store, &on_d(&free, dir.path()), &meta, &files)
        .await
        .unwrap();

    // On its own, the file that is already there.
    let store = store::Store::open_in_memory().unwrap();
    let full = free_is(Some(0));
    let here = vec![(whole_spec, whole)];
    manager
        .record_on(&store, &on_d(&full, dir.path()), &meta, &here)
        .await
        .expect("nothing to fetch: never refused");
}

/// Resuming a paused download checks the bytes it has left in the same way, and so does
/// asking for its files again (which goes on with it, or starts afresh in place of a
/// failed one). Refused, the download is left exactly as it was.
#[tokio::test]
async fn resuming_a_download_checks_the_bytes_it_has_left() {
    let dir = Scratch::new();
    let (spec, dest) = file(&dir.path().join("Sample-7B-Q8_0.gguf"), 3000);
    let files = vec![(spec.clone(), dest.clone())];
    let store = store::Store::open_in_memory().unwrap();
    let manager = DownloadManager::default();
    let meta = group_meta(None);
    let group = new_group(manager.record(&store, &meta, &files).await.unwrap());
    set_all(&store, &group, S::Paused).await;
    partial(&dest, &spec, 1000);

    let free = free_is(Some(2000 + SPACE_MARGIN_BYTES - 1));
    let tight = on_d(&free, dir.path());
    let err = manager
        .ready_to_resume_on(&store, &tight, &group)
        .await
        .unwrap_err();
    assert_eq!(
        (err.code.as_str(), err.next_step.as_str()),
        ("disk_full", "Free some space, then try again.")
    );
    assert_eq!(statuses(&store, &group).await, vec![S::Paused]);
    let err = manager
        .record_on(&store, &tight, &meta, &files)
        .await
        .unwrap_err();
    assert_eq!(err.code, "disk_full", "Download again goes on with it");
    assert_eq!(statuses(&store, &group).await, vec![S::Paused]);

    set_all(&store, &group, S::Failed).await;
    let err = manager
        .record_on(&store, &tight, &meta, &files)
        .await
        .unwrap_err();
    assert_eq!(err.code, "disk_full", "Download again starts afresh");
    assert_eq!(
        statuses(&store, &group).await,
        vec![S::Failed],
        "the failed download is not forgotten"
    );

    let free = free_is(Some(2000 + SPACE_MARGIN_BYTES));
    manager
        .ready_to_resume_on(&store, &on_d(&free, dir.path()), &group)
        .await
        .unwrap();
    assert_eq!(statuses(&store, &group).await, vec![S::Queued]);
}

/// When the system does not say how much is free, or which volume a file goes to, the
/// download starts and goes on as before.
#[tokio::test]
async fn a_disk_that_cannot_be_read_refuses_nothing() {
    let dir = Scratch::new();
    let store = store::Store::open_in_memory().unwrap();
    let manager = DownloadManager::default();
    let meta = group_meta(None);

    let unread = free_is(None);
    let files = vec![file(&dir.path().join("Sample-7B-Q8_0.gguf"), 500 * GB)];
    let group = new_group(
        manager
            .record_on(&store, &on_d(&unread, dir.path()), &meta, &files)
            .await
            .unwrap(),
    );
    set_all(&store, &group, S::Paused).await;
    manager
        .ready_to_resume_on(&store, &on_d(&unread, dir.path()), &group)
        .await
        .unwrap();
    assert_eq!(statuses(&store, &group).await, vec![S::Queued]);

    let full = free_is(Some(0));
    let nowhere = Disk {
        free: &full,
        volume: &|_| None,
        models_dir: dir.path(),
    };
    let files = vec![file(&dir.path().join("Other-7B-Q8_0.gguf"), 500 * GB)];
    manager
        .record_on(&store, &nowhere, &meta, &files)
        .await
        .expect("a volume that is not known is not checked");
}

/// Two downloads started one after the other cannot both take the room only one has: what
/// a download that is going still fetches counts against the volume it writes to, and the
/// refusal says what that leaves. A download to another volume is not held up by it. A
/// paused download counts for nothing until it is resumed, and is refused then.
#[tokio::test]
async fn a_download_that_is_going_counts_against_its_volume() {
    let dir = Scratch::new();
    let big = vec![file(&dir.path().join("Big-70B-Q8_0.gguf"), 30 * GB)];
    let small = vec![file(&dir.path().join("Small-7B-Q8_0.gguf"), 8 * GB)];
    let other = vec![file(
        &dir.path().join("elsewhere/Other-7B-Q8_0.gguf"),
        8 * GB,
    )];
    let store = store::Store::open_in_memory().unwrap();
    let manager = DownloadManager::default();
    let meta = group_meta(None);
    // Room for either of the two, with the margin, and not for both.
    let free = free_is(Some(38 * GB + SPACE_MARGIN_BYTES - 1));
    let volume = |p: &Path| {
        let drive = if p.to_string_lossy().contains("elsewhere") {
            "E:"
        } else {
            "D:"
        };
        Some(drive.to_string())
    };
    let disk = Disk {
        free: &free,
        volume: &volume,
        models_dir: dir.path(),
    };

    let first = new_group(manager.record_on(&store, &disk, &meta, &big).await.unwrap());
    let _task = fake_task(&manager, &first);
    let err = manager
        .record_on(&store, &disk, &meta, &small)
        .await
        .unwrap_err();
    assert_eq!(
        (err.code.as_str(), err.message),
        (
            "disk_full",
            format!(
                "Not enough disk space: this needs 9.1 GB and 9.0 GB is free on {}.",
                place_on_d(dir.path())
            )
        )
    );
    manager
        .record_on(&store, &disk, &meta, &other)
        .await
        .expect("another volume's room is its own");

    // Paused, the first holds no room: the second starts, and the first cannot go on
    // beside it.
    manager.running.lock().unwrap().remove(&first);
    set_all(&store, &first, S::Paused).await;
    let second = new_group(
        manager
            .record_on(&store, &disk, &meta, &small)
            .await
            .unwrap(),
    );
    let _task = fake_task(&manager, &second);
    let err = manager
        .ready_to_resume_on(&store, &disk, &first)
        .await
        .unwrap_err();
    assert_eq!(err.code, "disk_full");
    assert_eq!(statuses(&store, &first).await, vec![S::Paused]);

    // Once the second has stopped, the first goes on.
    manager.running.lock().unwrap().remove(&second);
    manager
        .ready_to_resume_on(&store, &disk, &first)
        .await
        .unwrap();
    assert_eq!(statuses(&store, &first).await, vec![S::Queued]);
}

/// A download whose files go to two volumes (a model, and an image file next to a model
/// added from another disk) is checked on each, with the bytes that go there.
#[test]
fn each_volume_a_download_writes_to_is_checked_on_its_own() {
    let elsewhere = |p: &Path| p.starts_with("/other");
    let volume = |p: &Path| Some(if elsewhere(p) { "E:" } else { "D:" }.to_string());
    let mine = vec![
        (PathBuf::from("/models/a/b/c-00001-of-00002.gguf"), 5 * GB),
        (PathBuf::from("/other/mmproj-c.gguf"), GB),
        (PathBuf::from("/models/a/b/c-00002-of-00002.gguf"), 5 * GB),
    ];
    let roomy = 10 * GB + SPACE_MARGIN_BYTES;
    let tight = |p: &Path| {
        Some(if elsewhere(p) {
            roomy - 9 * GB - 1
        } else {
            roomy
        })
    };
    let disk = Disk {
        free: &tight,
        volume: &volume,
        models_dir: Path::new("/models"),
    };
    let err = check_room(&disk, &mine, &[]).unwrap_err();
    let place = if cfg!(windows) { "E:" } else { "/other" };
    assert_eq!(
        err.message,
        format!("Not enough disk space: this needs 2.1 GB and 2.0 GB is free on {place}.")
    );

    let free = free_is(Some(roomy));
    let disk = Disk {
        free: &free,
        volume: &volume,
        models_dir: Path::new("/models"),
    };
    check_room(&disk, &mine, &[]).unwrap();
    let going = vec![(PathBuf::from("/models/x/y/z.gguf"), 1)];
    assert_eq!(
        check_room(&disk, &mine, &going).unwrap_err().code,
        "disk_full"
    );
}

/// The place a download writes to is named as a person knows it: on Windows the drive,
/// elsewhere the models folder (for a file outside it, the file's own folder), as it is.
#[test]
fn the_place_is_named_as_a_person_knows_it() {
    for (path, drive) in [
        (r"C:\Users\me\models\a\b.gguf", Some("C:")),
        (r"c:\models", Some("C:")),
        (r"\\?\D:\models\b.gguf", Some("D:")),
        (r"\\nas\models\a\b.gguf", Some(r"\\nas\models")),
        (r"\\?\UNC\nas\models\a\b.gguf", Some(r"\\nas\models")),
        ("d:/models/a/b.gguf", Some("D:")),
        ("//nas/models/a/b.gguf", Some(r"\\nas\models")),
        (r"\\nas", None),
        (r"models\b.gguf", None),
        ("/home/me/models/b.gguf", None),
        ("", None),
    ] {
        assert_eq!(windows_drive(path).as_deref(), drive, "{path}");
    }
    let models = Path::new("/home/me/harnessUI/models");
    assert_eq!(
        place_name(
            "D:",
            Path::new(r"D:\models\a\b.gguf"),
            Path::new(r"D:\models"),
            true
        ),
        "D:"
    );
    assert_eq!(
        place_name(
            "2049",
            Path::new("/home/me/harnessUI/models/a/b/c.gguf"),
            models,
            false
        ),
        "/home/me/harnessUI/models"
    );
    assert_eq!(
        place_name(
            "2049",
            Path::new("/mnt/big/gguf/mmproj-c.gguf"),
            models,
            false
        ),
        "/mnt/big/gguf"
    );
}

/// What a download needs is rounded up and what is free rounded down to the tenth of a
/// gigabyte shown, so the two numbers never read as if it fitted.
#[test]
fn the_refusal_never_reads_as_if_it_fitted() {
    let err = no_room(5_949_000_000, 5_948_000_000, "C:", String::new());
    assert_eq!(
        err.message,
        "Not enough disk space: this needs 6.0 GB and 5.9 GB is free on C:."
    );
    let err = no_room(
        SPACE_MARGIN_BYTES + 1,
        99_999_999,
        r"\\nas\models",
        String::new(),
    );
    assert_eq!(
        err.message,
        r"Not enough disk space: this needs 1.1 GB and 0.0 GB is free on \\nas\models."
    );
}

/// The computer's own disk: a folder and a file not yet in it are on one volume, whose
/// free space reads.
#[test]
fn the_computers_own_disk_is_read() {
    let dir = Scratch::new();
    let disk = Disk::system(dir.path());
    let not_yet = dir.path().join("not/yet/there.gguf");
    let here = (disk.volume)(dir.path());
    assert!(here.is_some());
    assert_eq!((disk.volume)(&not_yet), here);
    assert!((disk.free)(&not_yet).is_some());
}

// ---- 0.3.0 (Voice): a suggested voice model's download -----------------------------------

/// The bundled catalog's Kokoro 82M, planned into `models` as `voice_download_suggested`
/// plans it.
fn kokoro_download(models: &Path) -> crate::voice::models::PlannedDownload {
    let entry = models::voice::voice_catalog(&models::catalog::Catalog::bundled())
        .entries
        .into_iter()
        .find(|e| e.id == "kokoro-82m-f32")
        .unwrap();
    crate::voice::models::plan_download(&entry, models, &[]).unwrap()
}

/// A voice model's download is checked for room as any download is (Task F5), and refused
/// before anything is recorded; once recorded, Downloads and Voice tell it by its voice
/// model's id, and never take it for a picture or video model or a LoRA.
#[tokio::test]
async fn a_voice_download_that_will_not_fit_is_refused_and_one_that_fits_names_its_model() {
    let dir = Scratch::new();
    let planned = kokoro_download(dir.path());
    let store = store::Store::open_in_memory().unwrap();
    let manager = DownloadManager::default();
    let needs: u64 = planned.files.iter().map(|(spec, _)| spec.size).sum();
    assert_eq!(needs, 270_230_752);

    let free = free_is(Some(needs + SPACE_MARGIN_BYTES - 1));
    let err = manager
        .record_on(
            &store,
            &on_d(&free, dir.path()),
            &planned.meta,
            &planned.files,
        )
        .await
        .unwrap_err();
    assert_eq!(
        (err.code.as_str(), err.message),
        (
            "disk_full",
            format!(
                "Not enough disk space: this needs 1.4 GB and 1.3 GB is free on {}.",
                place_on_d(dir.path())
            )
        )
    );
    assert!(store.list_downloads(None).await.unwrap().is_empty());

    let free = free_is(Some(needs + SPACE_MARGIN_BYTES));
    let group = new_group(
        manager
            .record_on(
                &store,
                &on_d(&free, dir.path()),
                &planned.meta,
                &planned.files,
            )
            .await
            .unwrap(),
    );
    let dto = manager.group_dto(&store, &group).await.unwrap().unwrap();
    assert_eq!(
        (
            dto.voice_model_id.as_deref(),
            dto.label.as_str(),
            dto.file_count,
            dto.generator_kind,
            dto.gen_model_id,
            dto.lora_id
        ),
        (
            Some("catalog:kokoro-82m-f32"),
            "Kokoro 82M",
            2,
            None,
            None,
            None
        )
    );
    // Task X1: the paths of its two files in their repository, so two searched voice models
    // of one name read apart in Downloads.
    assert_eq!(
        (dto.voice_backbone.as_deref(), dto.voice_mmproj.as_deref()),
        (
            Some("Kokoro-82M-F32.gguf"),
            Some("mmproj-Kokoro-82M-F16.gguf")
        )
    );
    assert_eq!(
        voice_downloads(&store).await.unwrap(),
        HashMap::from([("catalog:kokoro-82m-f32".to_owned(), group.clone())])
    );
    set_all(&store, &group, S::Completed).await;
    assert!(voice_downloads(&store).await.unwrap().is_empty(), "done");
}

/// A chat download of the same file never joins a voice model's download (it would add a
/// chat model in its place); the voice model asked again follows its own.
#[test]
fn a_chat_download_never_joins_a_voice_models_download() {
    let planned = kokoro_download(Path::new("/models"));
    let dests: Vec<&Path> = planned.files.iter().map(|(_, d)| d.as_path()).collect();
    let rows: Vec<store::Download> = dests
        .iter()
        .map(|d| row("v", d, 1, S::Downloading))
        .collect();
    let metas = [("v", planned.meta.clone())];
    assert_eq!(
        plan(&group_meta(None), &dests, &rows, &metas, &["v"]),
        Start::Busy { running: true }
    );
    assert_eq!(
        plan(&planned.meta, &dests, &rows, &metas, &["v"]),
        Start::Join("v".into())
    );
}

/// A voice model Voice can't run removes only the files its group wrote; a file the
/// download found already in place (and only checked) stays. Its words say why.
#[tokio::test]
async fn a_refused_voice_model_removes_only_the_files_its_group_wrote() {
    use models::gguf::testing::Writer;
    let dir = Scratch::new();
    let models = dir.path().join("models");
    let planned = kokoro_download(&models);
    let store = store::Store::open_in_memory().unwrap();
    let group = DownloadManager::default()
        .record_group(&store, &planned.meta, &planned.files)
        .await
        .unwrap();
    let (backbone, mmproj) = (&planned.files[0].1, &planned.files[1].1);
    let write = |dest: &Path, bytes: Vec<u8>| {
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::write(dest, bytes).unwrap();
    };
    write(
        backbone,
        Writer::new()
            .str("general.architecture", "kokoro")
            .str("general.type", "model")
            .build(),
    );
    write(
        mmproj,
        Writer::new()
            .str("general.type", "mmproj")
            .bool("clip.has_gen_audio_encoder", true)
            .str("clip.gen.audio.projector_type", "moshi_gen")
            .build(),
    );
    set_all(&store, &group, S::Verifying).await;
    // The download wrote the mmproj; the backbone was in place already.
    note_written(&store, &group, &mmproj.display().to_string())
        .await
        .unwrap();

    let e = register_voice_model(&store, &models, &group, &planned.meta)
        .await
        .unwrap_err();
    assert_eq!(
        (e.code.as_str(), e.message.as_str()),
        (
            "voice_cant_run",
            "Voice can't run this model: it works only in live conversation."
        )
    );
    assert!(store.voice_models().await.unwrap().is_empty());
    assert!(!mmproj.exists(), "the file the download wrote goes");
    assert!(backbone.exists(), "the file found in place stays");
    assert!(store.list_models().await.unwrap().is_empty());
    assert!(store.list_gen_models().await.unwrap().is_empty());
}

/// 0.3.0 (Task VB): a voice model's download refused as one Voice can't run (its files
/// gone) is no longer its suggestion's download, so Get models never offers to resume it
/// (fetching it all again for the same refusal); the downloads list keeps it, with its
/// plain reason, until it is dismissed.
#[tokio::test]
async fn a_refused_voice_download_is_no_longer_its_suggestions_download() {
    let dir = Scratch::new();
    let planned = kokoro_download(&dir.path().join("models"));
    let store = store::Store::open_in_memory().unwrap();
    let manager = DownloadManager::default();
    let group = manager
        .record_group(&store, &planned.meta, &planned.files)
        .await
        .unwrap();
    // As the group's task records a refusal (`run_group`).
    let refused = crate::voice::errors::cant_run(models::voice::CantRun::LiveOnly);
    mark_failed(&store, &group, &refused).await.unwrap();

    assert!(voice_downloads(&store).await.unwrap().is_empty());
    let listed = crate::voice::models::list(&store, &models::catalog::Catalog::bundled())
        .await
        .unwrap();
    let kokoro = listed
        .suggested
        .iter()
        .find(|s| s.catalog_id == "kokoro-82m-f32")
        .unwrap();
    assert_eq!(kokoro.download_group, None);
    let dto = manager.group_dto(&store, &group).await.unwrap().unwrap();
    assert_eq!(
        dto.voice_model_id.as_deref(),
        Some("catalog:kokoro-82m-f32")
    );
    let rows = store.list_downloads(Some(group.clone())).await.unwrap();
    assert_eq!(rows.len(), 2);
    for row in rows {
        let e: AppError = serde_json::from_str(row.error.as_deref().unwrap()).unwrap();
        assert_eq!(
            (row.status, e.message.as_str()),
            (
                S::Failed,
                "Voice can't run this model: it works only in live conversation."
            )
        );
    }

    // A download that failed while fetching can go on: it stays the suggestion's.
    let other = Scratch::new();
    let planned = kokoro_download(&other.path().join("models"));
    let store = store::Store::open_in_memory().unwrap();
    let group = manager
        .record_group(&store, &planned.meta, &planned.files)
        .await
        .unwrap();
    set_all(&store, &group, S::Failed).await;
    assert_eq!(
        voice_downloads(&store).await.unwrap(),
        HashMap::from([("catalog:kokoro-82m-f32".to_owned(), group)])
    );
}

/// A voice model's files all checked but its last step failed: the row says it could not
/// be added to Voice, and Resume tries again.
#[test]
fn a_voice_models_last_step_says_voice() {
    let planned = kokoro_download(Path::new("/models"));
    let err = last_step_error(&planned.meta, &AppError::internal("locked"));
    assert_eq!(
        err.message,
        "The voice model was downloaded, but it could not be added to Voice. Something went wrong inside the app."
    );
    assert_eq!(err.code, LAST_STEP_FAILED);
}
