//! Changing the update settings: a new channel drops what the old one offered, other settings
//! keep it, and a save that fails or races leaves disk and memory agreeing.

use super::*;

#[tokio::test]
async fn a_new_channel_mid_download_aborts_it_and_forgets_the_bytes() {
    let dir = Dir::new("chan-dl");
    let u = configured(&dir);
    put(&u, Stage::Downloading);
    let (task, dropped) = pending_download();
    {
        let mut inner = u.lock();
        inner.download = Some(task);
        inner.installer = Some(Arc::new(vec![1, 2, 3]));
    }
    let beta = UpdateSettings {
        channel: UpdateChannel::Beta,
        ..UpdateSettings::default()
    };
    assert_eq!(u.set_settings(app().handle(), beta).await.unwrap(), beta);
    assert!(aborted(dropped).await);
    let status = u.status();
    assert_eq!(status.state, UpdateState::Idle);
    assert_eq!(status.channel, UpdateChannel::Beta);
    assert_eq!(status.last_checked, None);
    assert!(u.lock().installer.is_none() && u.lock().offered.is_none());
    assert_eq!(update_settings::load(&u.0.settings_path), (beta, None));
}

#[tokio::test]
async fn a_new_channel_when_ready_drops_the_installer_of_the_old_one() {
    let dir = Dir::new("chan-ready");
    let u = configured(&dir);
    put(&u, Stage::Ready);
    u.lock().installer = Some(Arc::new(vec![0; 4]));
    let beta = UpdateSettings {
        channel: UpdateChannel::Beta,
        ..UpdateSettings::default()
    };
    u.set_settings(app().handle(), beta).await.unwrap();
    assert!(
        u.install(app().handle()).await.is_err(),
        "a stable installer survived the switch"
    );
}

#[tokio::test]
async fn other_settings_keep_the_update_in_hand() {
    let dir = Dir::new("same-chan");
    let u = configured(&dir);
    put(&u, Stage::Ready);
    u.lock().installer = Some(Arc::new(vec![0; 4]));
    let generation = u.lock().generation;
    let s = UpdateSettings {
        install: UpdateInstall::OnQuit,
        check: UpdateCheck::Manual,
        ..UpdateSettings::default()
    };
    u.set_settings(app().handle(), s).await.unwrap();
    assert!(matches!(u.status().state, UpdateState::Ready { .. }));
    assert!(u.lock().installer.is_some());
    assert_eq!(u.lock().generation, generation);
}

#[tokio::test]
async fn settings_that_cannot_be_saved_are_refused_and_not_applied() {
    let dir = Dir::new("unsaved");
    // The data folder is a file: nothing can be written under it.
    let blocked = dir.0.join("blocked");
    std::fs::write(&blocked, "a file").unwrap();
    let (u, _) = Updates::new(
        "0.1.0".into(),
        &blocked,
        Ok(vec![BASE.into()].into()),
        sidecar(),
        "main",
    );
    put(&u, Stage::Ready);
    let beta = UpdateSettings {
        channel: UpdateChannel::Beta,
        ..UpdateSettings::default()
    };
    assert!(u.set_settings(app().handle(), beta).await.is_err());
    assert_eq!(u.settings(), UpdateSettings::default());
    assert!(matches!(u.status().state, UpdateState::Ready { .. }));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_settings_writes_leave_disk_and_memory_agreeing() {
    let dir = Dir::new("race");
    let u = configured(&dir);
    let mock = app();
    let app = mock.handle().clone();
    let mut tasks = Vec::new();
    for i in 0..64u32 {
        let (u, app) = (u.clone(), app.clone());
        tasks.push(tokio::spawn(async move {
            let channel = if i % 2 == 0 {
                UpdateChannel::Beta
            } else {
                UpdateChannel::Stable
            };
            let s = UpdateSettings {
                channel,
                ..UpdateSettings::default()
            };
            u.set_settings(&app, s).await
        }));
    }
    for t in tasks {
        assert!(t.await.unwrap().is_ok(), "a concurrent save failed");
    }
    let (on_disk, warning) = update_settings::load(&u.0.settings_path);
    assert_eq!(warning, None);
    assert_eq!(on_disk, u.settings(), "the file and the app disagree");
}
