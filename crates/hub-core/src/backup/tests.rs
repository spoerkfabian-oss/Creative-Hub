use super::*;

/// 2026-12-27 15:30:12.
const NOW: u64 = 1_798_385_412;

fn write(path: PathBuf, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A home folder with settings and projects of three apps.
fn home(root: &Path) -> UserDirs {
    let home = root.join("anna");
    let dirs = UserDirs {
        platform: Platform::Linux,
        home: Some(home.clone()),
        config: Some(home.join(".config")),
        data: Some(home.join(".local/share")),
        state: None,
    };
    let game = home.join("Documents/Ungine Projects/Game");
    write(game.join("Game.ungineproj"), "game");
    write(game.join("Content/level.scene"), "level");
    write(game.join("Saved/Cache/big"), "computed");
    write(game.join("Saved/layout"), "layout");
    let recent = json!({"projects": [
        {"file": game.join("Game.ungineproj")},
        {"file": home.join("gone/Old.ungineproj")},
    ]});
    let ungine = home.join(".config/ungine");
    write(ungine.join("recent_projects.json"), &recent.to_string());
    write(ungine.join("keys/a.key"), "secret");
    write(home.join("Documents/song.musiton"), "song");
    write(home.join("Documents/audio/take.wav"), "take");
    write(home.join("Documents/tax.pdf"), "private");
    let recent = json!({"recent_projects": [home.join("Documents/song.musiton")]});
    write(
        home.join(".config/musiton/settings.json"),
        &recent.to_string(),
    );
    write(
        dirs.data.as_ref().unwrap().join("musiton/Received/hit.wav"),
        "hit",
    );
    let vault = home.join("Notes");
    write(vault.join("a.md"), "note");
    fs::create_dir_all(vault.join("empty")).unwrap();
    write(
        home.join(".config/knowlify/last-vault.txt"),
        &format!("{}\n", vault.display()),
    );
    dirs
}

fn all(_: u64, _: u64) -> bool {
    true
}

fn names(plan: &Plan) -> Vec<(Option<AppId>, &str)> {
    plan.items.iter().map(|i| (i.app, &*i.name)).collect()
}

/// The names in the zip file.
fn inside(file: &Path) -> Vec<String> {
    let zip = open_zip(file).unwrap();
    let mut names: Vec<_> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
    names.sort();
    names
}

#[test]
fn settings_and_recent_projects_are_found() {
    let tmp = tempfile::tempdir().unwrap();
    let dirs = home(tmp.path());
    let home = dirs.home.clone().unwrap();
    let extra = [home.join("Notes"), home.clone(), home.join("nowhere")];
    let plan = plan(&dirs, None, &extra, &[]);
    assert_eq!(
        names(&plan),
        [
            (Some(AppId::Ungine), "settings"),
            (Some(AppId::Musiton), "settings"),
            (Some(AppId::Musiton), "received"),
            (Some(AppId::Knowlify), "settings"),
            (Some(AppId::Ungine), "Game"),
            (Some(AppId::Musiton), "Documents"),
            (Some(AppId::Knowlify), "Notes"),
        ]
    );
    let missing = [&extra[2], &extra[1], &home.join("gone")];
    assert_eq!(plan.missing.len(), 3);
    for dir in missing {
        assert!(plan.missing.contains(&dir.display().to_string()));
    }
    let one = super::plan(&dirs, Some(AppId::Knowlify), &extra, &[]);
    assert_eq!(one.items.len(), 2);
    // A chosen folder that holds projects takes their place.
    let documents = [home.join("Documents")];
    let whole = super::plan(&dirs, None, &documents, &[]);
    assert!(names(&whole).contains(&(None, "Documents")));
    assert!(!names(&whole).contains(&(Some(AppId::Ungine), "Game")));
    let none = UserDirs::none(Platform::Linux);
    assert_eq!(super::plan(&none, None, &[], &[]), Plan::default());
}

#[test]
fn a_backup_holds_the_files_but_no_secrets_and_no_others() {
    let tmp = tempfile::tempdir().unwrap();
    let dirs = home(tmp.path());
    // Backups inside a project are not backed up again.
    let target = dirs.home.as_ref().unwrap().join("Notes/backups");
    let plan = plan(&dirs, None, &[], &[]);
    let made = create(&plan, &target, None, Some(12), NOW, &all).unwrap();
    assert_eq!(made.left_out, plan.missing);
    assert!(made.file.ends_with("creative-hub-2026-12-27-153012.zip"));
    assert_eq!(
        inside(&made.file),
        [
            "backup.json",
            "projects/knowlify/Notes/a.md",
            "projects/knowlify/Notes/empty/",
            "projects/musiton/Documents/audio/",
            "projects/musiton/Documents/audio/take.wav",
            "projects/musiton/Documents/song.musiton",
            "projects/ungine/Game/Content/",
            "projects/ungine/Game/Content/level.scene",
            "projects/ungine/Game/Game.ungineproj",
            "projects/ungine/Game/Saved/",
            "projects/ungine/Game/Saved/layout",
            "settings/knowlify/settings/last-vault.txt",
            "settings/musiton/received/hit.wav",
            "settings/musiton/settings/settings.json",
            "settings/ungine/settings/recent_projects.json",
        ]
    );
    // The hub was closed during the backup before.
    write(target.join("creative-hub-2026-12-26-000000.part"), "half");
    write(target.join("mine.part"), "stays");
    create(&plan, &target, None, None, NOW + 1, &all).unwrap();
    assert_eq!(fs::read_dir(&target).unwrap().count(), 3);
    let again = create(&plan, &target, None, None, NOW, &all);
    assert!(again.is_err(), "a backup is never overwritten");
    assert_eq!(list(&target).len(), 2);
}

/// Whether a second backup of the folder `chosen` in `target` holds the first one; both are
/// named from a folder that holds the home folder `anna` and `link`, a link to its documents.
fn holds_the_first(chosen: &str, target: &str) -> bool {
    let tmp = tempfile::tempdir().unwrap();
    let dirs = home(tmp.path());
    #[cfg(unix)]
    std::os::unix::fs::symlink(tmp.path().join("anna/Documents"), tmp.path().join("link")).unwrap();
    let target = tmp.path().join(target);
    let plan = plan(&dirs, None, &[tmp.path().join(chosen)], &[]);
    create(&plan, &target, None, None, NOW, &all).unwrap();
    let made = create(&plan, &target, None, None, NOW + 1, &all).unwrap();
    let files = inside(&made.file);
    assert!(files.iter().any(|f| f.ends_with("/tax.pdf")), "{files:?}");
    files.iter().any(|f| f.ends_with(".zip"))
}

#[test]
fn a_backup_never_holds_earlier_backups() {
    // The folder with the backups is backed up itself, or one around it.
    assert!(!holds_the_first("anna/Documents", "anna/Documents"));
    assert!(!holds_the_first("anna/Documents", "anna/Documents/Backups"));
}

#[cfg(unix)]
#[test]
fn a_link_does_not_hide_that_backups_lie_inside() {
    assert!(!holds_the_first("anna/Documents", "link/Backups"));
    assert!(!holds_the_first("link", "anna/Documents/Backups"));
}

#[test]
fn a_stopped_backup_leaves_nothing_behind() {
    let tmp = tempfile::tempdir().unwrap();
    let dirs = home(tmp.path());
    let target = tmp.path().join("backups");
    let plan = plan(&dirs, None, &[], &[]);
    let stopped = create(&plan, &target, None, None, NOW, &|done, _| done == 0);
    assert!(matches!(stopped, Err(BackupError::Cancelled)));
    assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
    let nothing = create(&Plan::default(), &target, None, None, NOW, &all);
    assert!(matches!(nothing, Err(BackupError::Nothing)));
}

#[test]
fn a_project_is_packed_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let dirs = home(tmp.path());
    let home = dirs.home.as_deref().unwrap();
    let documents = home.join("Documents");
    let target = tmp.path().join("usb");
    let project = |app, path: PathBuf| Project { app, path };
    let pack = |project: &Project, dir: &Path| pack(project, Some(home), dir, NOW, &all);

    let song = project(AppId::Musiton, documents.join("song.musiton"));
    // A song may be packed beside itself; what else lies there does not go in.
    for dir in [&documents, &target] {
        let made = pack(&song, dir).unwrap();
        assert_eq!(made.file, dir.join("song 2026-12-27-153012.zip"));
        assert!(made.left_out.is_empty());
        let all = ["song/audio/", "song/audio/take.wav", "song/song.musiton"];
        assert_eq!(inside(&made.file), all);
    }
    assert!(pack(&song, &target).is_err(), "nothing is overwritten");
    let audio = pack(&song, &documents.join("audio"));
    assert!(matches!(audio, Err(BackupError::Inside)));

    let game = documents.join("Ungine Projects/Game");
    let ungine = project(AppId::Ungine, game.join("Game.ungineproj"));
    let made = pack(&ungine, &target).unwrap();
    assert_eq!(
        inside(&made.file),
        [
            "Game/Content/",
            "Game/Content/level.scene",
            "Game/Game.ungineproj",
            "Game/Saved/",
            "Game/Saved/layout",
        ]
    );
    for dir in [game.clone(), game.join("Content")] {
        assert!(matches!(pack(&ungine, &dir), Err(BackupError::Inside)));
    }
    for path in [home.to_path_buf(), home.join("gone")] {
        let result = pack(&project(AppId::Knowlify, path), &target);
        assert!(matches!(result, Err(BackupError::NoProject)));
    }
    let notes = project(AppId::Knowlify, home.join("Notes"));
    let stopped = super::pack(&notes, Some(home), &target, NOW, &|done, _| done == 0);
    assert!(matches!(stopped, Err(BackupError::Cancelled)));
    assert_eq!(fs::read_dir(&target).unwrap().count(), 2, "nothing half");
}

#[test]
fn two_hubs_do_not_write_the_same_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dirs = home(tmp.path());
    let home = dirs.home.as_deref().unwrap();
    let target = tmp.path().join("usb");
    let notes = Project {
        app: AppId::Knowlify,
        path: home.join("Notes"),
    };
    let pack = |watch: Watch<'_>| pack(&notes, Some(home), &target, NOW, watch);
    let plan = plan(&dirs, None, &[], &[]);
    let create = |watch: Watch<'_>| create(&plan, &target, None, None, NOW, watch);
    let taken = |result: Result<Made, BackupError>| match result {
        Err(BackupError::Io(e)) => e.kind() == io::ErrorKind::AlreadyExists,
        _ => false,
    };
    // The second hub comes while the first one writes and while it reads the file again.
    let packed = pack(&|_, _| {
        assert!(taken(pack(&all)));
        true
    });
    let saved = create(&|_, _| {
        assert!(taken(create(&all)));
        true
    });
    for made in [packed.unwrap(), saved.unwrap()] {
        assert!(!inside(&made.file).is_empty());
    }
    assert!(taken(pack(&all)) && taken(create(&all)));
    assert_eq!(fs::read_dir(&target).unwrap().count(), 2, "nothing half");
}

#[cfg(unix)]
#[test]
fn nothing_is_brought_back_through_a_link_to_a_wrong_place() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let dirs = home(tmp.path());
    let home = dirs.home.clone().unwrap();
    let part = |parts: &[&str]| Part {
        app: None,
        kind: Kind::Project,
        name: "x".to_owned(),
        folder: "projects/folders/x".to_owned(),
        place: Origin::BelowHome(parts.iter().map(|p| (*p).to_owned()).collect()),
    };
    let place = |parts: &[&str]| project_place(&part(parts), &dirs, &[]);
    fs::create_dir(home.join("Disk")).unwrap();
    symlink(home.join("Disk"), home.join("Music")).unwrap();
    symlink(home.join(".config"), home.join("Look")).unwrap();
    assert_eq!(place(&["Music", "x"]).unwrap(), home.join("Music/x"));
    assert_eq!(place(&["Look", "x"]).unwrap(), home.join("Restored/x"));
    // The project's folder itself.
    let names = [OsString::from("a")];
    let free = free_place(home.join("Music"), &names);
    assert_eq!(free, home.join("Music (restored)"));
    assert_eq!(free_place(home.join("Disk"), &names), home.join("Disk"));
    symlink(home.join(".config"), home.join("Restored")).unwrap();
    assert!(place(&["Look", "x"]).is_err());
}

#[test]
fn another_computer_gets_everything_back() {
    let tmp = tempfile::tempdir().unwrap();
    let dirs = home(tmp.path());
    let plan = plan(&dirs, None, &[], &[]);
    let made = create(&plan, &tmp.path().join("b"), None, None, NOW, &all).unwrap();
    let new = tmp.path().join("bert");
    let dirs = UserDirs {
        home: Some(new.clone()),
        config: Some(new.join(".config")),
        data: Some(new.join(".local/share")),
        state: None,
        ..dirs
    };
    // The folder is there already, but without the song.
    write(new.join("Documents/other.pdf"), "stays");
    let parts = contents(&made.file).unwrap().parts;
    assert_eq!(parts.len(), 7);
    for part in &parts {
        restore(&made.file, part, &dirs, NOW, &|_| None, &all).unwrap();
    }
    let read = |path: &str| fs::read_to_string(new.join(path)).unwrap();
    assert_eq!(read("Documents/song.musiton"), "song");
    assert_eq!(read("Documents/audio/take.wav"), "take");
    assert_eq!(read(".local/share/musiton/Received/hit.wav"), "hit");
    assert_eq!(read("Documents/other.pdf"), "stays");
    assert_eq!(
        read("Documents/Ungine Projects/Game/Content/level.scene"),
        "level"
    );
    assert!(new.join("Notes/empty").is_dir());
    assert!(read(".config/musiton/settings.json").contains("song.musiton"));
    assert!(!new.join("Notes").join(UNPACKED).exists());
    let time = |home: &Path| {
        let data = fs::metadata(home.join("Notes/a.md")).unwrap();
        data.modified()
            .unwrap()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
    };
    // Zip files count in steps of two seconds.
    assert!(time(&tmp.path().join("anna")).abs_diff(time(&new)) <= 2);
}

#[test]
fn nothing_is_overwritten() {
    let tmp = tempfile::tempdir().unwrap();
    let dirs = home(tmp.path());
    let home = dirs.home.clone().unwrap();
    let plan = plan(&dirs, Some(AppId::Knowlify), &[], &[]);
    let app = Some(AppId::Knowlify);
    let made = create(&plan, &tmp.path().join("b"), app, None, NOW, &all).unwrap();
    write(home.join("Notes/a.md"), "newer");
    let vault = home.join(".config/knowlify");
    write(vault.join("last-vault.txt"), "other");
    write(vault.join("new.txt"), "not in the backup");
    let parts = contents(&made.file).unwrap().parts;
    for part in &parts {
        restore(&made.file, part, &dirs, NOW, &|_| None, &all).unwrap();
    }
    let read = |path: PathBuf| fs::read_to_string(path).unwrap();
    assert_eq!(read(home.join("Notes/a.md")), "newer");
    assert_eq!(read(home.join("Notes (restored)/a.md")), "note");
    let old = vault.join("before restore 2026-12-27-153012");
    assert_eq!(read(old.join("last-vault.txt")), "other");
    assert!(read(vault.join("last-vault.txt")).contains("Notes"));
    assert_eq!(read(vault.join("new.txt")), "not in the backup");
    // Once more in the same second: the user's own file is still kept.
    for part in &parts {
        restore(&made.file, part, &dirs, NOW, &|_| None, &all).unwrap();
    }
    assert_eq!(read(old.join("last-vault.txt")), "other");
    // Kept settings do not go into the next backup.
    let made = create(&plan, &tmp.path().join("b"), app, None, NOW + 1, &all).unwrap();
    assert!(!inside(&made.file).iter().any(|n| n.contains("before")));
}

#[test]
fn what_is_never_backed_up_is_not_brought_back() {
    let tmp = tempfile::tempdir().unwrap();
    let dirs = home(tmp.path());
    let ungine = dirs.config.clone().unwrap().join("ungine");
    let file = tmp.path().join("made by hand.zip");
    let mut zip = ZipWriter::new(File::create(&file).unwrap());
    for name in ["keys/a.key", "Editors/run", "layout.ini"] {
        let name = format!("settings/ungine/settings/{name}");
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(b"new").unwrap();
    }
    zip.finish().unwrap();
    let part = Part {
        app: Some(AppId::Ungine),
        kind: Kind::Settings("settings"),
        name: "settings".to_owned(),
        folder: "settings/ungine/settings".to_owned(),
        place: Origin::BelowHome(Vec::new()),
    };
    restore(&file, &part, &dirs, NOW, &|_| None, &all).unwrap();
    let read = |name: &str| fs::read_to_string(ungine.join(name)).unwrap();
    assert_eq!(
        (read("keys/a.key"), read("layout.ini")),
        ("secret".into(), "new".into())
    );
    assert!(!ungine.join("Editors").exists());
}

#[test]
fn a_backup_that_does_not_fit_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let dirs = home(tmp.path());
    let file = tmp.path().join("made by hand.zip");
    let mut zip = ZipWriter::new(File::create(&file).unwrap());
    zip.start_file("projects/song/a", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(&[0; 100]).unwrap();
    zip.finish().unwrap();
    let target = dirs.home.clone().unwrap().join("song");
    let part = Part {
        app: Some(AppId::Musiton),
        kind: Kind::Project,
        name: "song".to_owned(),
        folder: "projects/song".to_owned(),
        place: Origin::BelowHome(vec!["song".to_owned()]),
    };
    let error = restore(&file, &part, &dirs, NOW, &|_| Some(99), &all).unwrap_err();
    assert!(matches!(error, BackupError::NoSpace));
    assert!(!target.exists());
    // The rest of an interrupted try is gone before the space is looked at.
    write(target.join(UNPACKED).join("a"), "half");
    let free = |dir: &Path| Some(if dir.join(UNPACKED).exists() { 0 } else { 100 });
    restore(&file, &part, &dirs, NOW, &free, &all).unwrap();
    assert_eq!(fs::read(target.join("a")).unwrap(), [0; 100]);
}

#[test]
fn a_failed_exchange_is_undone() {
    let tmp = tempfile::tempdir().unwrap();
    let (from, to) = (tmp.path().join("from"), tmp.path().join("to"));
    write(from.join("a"), "new");
    write(to.join("a"), "old");
    let names = ["a".into(), "missing".into()];
    let aside = to.join("aside");
    assert!(put_in_place(&from, &to, &names, Some(&aside)).is_err());
    assert_eq!(fs::read_to_string(to.join("a")).unwrap(), "old");
    assert_eq!(fs::read_to_string(from.join("a")).unwrap(), "new");
}

#[test]
fn a_project_never_goes_into_a_folder_of_programs() {
    let tmp = tempfile::tempdir().unwrap();
    let dirs = home(tmp.path());
    let home = dirs.home.clone().unwrap();
    let with = |origin: Origin, names: &[OsString]| {
        let part = Part {
            app: None,
            kind: Kind::Project,
            name: "x".to_owned(),
            folder: "projects/folders/x".to_owned(),
            place: origin,
        };
        project_place(&part, &dirs, names).unwrap()
    };
    let place = |origin: Origin| with(origin, &[]);
    let below = |parts: &[&str]| Origin::BelowHome(parts.iter().map(|p| (*p).to_owned()).collect());
    assert_eq!(place(below(&["Music", "x"])), home.join("Music/x"));
    let restored = home.join("Restored/x");
    for bad in [
        below(&[]),
        below(&[".config", "autostart"]),
        below(&["..", "bert"]),
        below(&["AppData", "Roaming"]),
        below(&["appdata", "Roaming"]),
        below(&["AppData.", "Roaming"]),
        below(&["APPDAT~1", "Roaming"]),
        below(&["a/../../b"]),
        below(&["bin"]),
        below(&["Documents", "PowerShell"]),
        below(&["OneDrive", "Documents", "WindowsPowerShell", "x"]),
        Origin::Path(home.join(".config/autostart")),
        Origin::Path("relative".into()),
        Origin::Path(tmp.path().join("ANNA").join("x")),
        Origin::Path(tmp.path().join("no drive/x")),
    ] {
        assert_eq!(place(bad.clone()), restored, "{bad:?}");
    }
    // The folder itself is fine, but not what would come into it.
    let documents = || below(&["Documents"]);
    assert_eq!(with(documents(), &["a".into()]), home.join("Documents"));
    for bad in ["PowerShell", "windowspowershell", "PowerShell."] {
        assert_eq!(with(documents(), &[bad.into()]), restored, "{bad}");
    }
}

#[test]
fn only_old_backups_of_the_same_kind_are_deleted() {
    let tmp = tempfile::tempdir().unwrap();
    for name in [
        "creative-hub-2026-12-25-000000.zip",
        "creative-hub-2026-12-26-000000.zip",
        "creative-hub-2026-12-27-000000.zip",
        "creative-hub-musiton-2026-12-01-000000.zip",
        "creative-hub-2026-12-24.zip",
        "creative-hub-mine-2026-12-24-000000.zip",
        "holiday.zip",
    ] {
        write(tmp.path().join(name), "x");
    }
    let found = list(tmp.path());
    assert_eq!(found.len(), 4);
    assert_eq!(found[3].app, Some(AppId::Musiton));
    let new = tmp.path().join("creative-hub-2026-12-27-000000.zip");
    remove_old(tmp.path(), None, 2, &new).unwrap();
    let left: Vec<_> = list(tmp.path()).iter().map(|b| b.created).collect();
    assert_eq!(left.len(), 3);
    assert_eq!(stamp(left[1]), "2026-12-26-000000");
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 6);
    // The clock was wrong: the newest one has the oldest time.
    let new = tmp.path().join("creative-hub-2001-01-01-000000.zip");
    write(new.clone(), "x");
    remove_old(tmp.path(), None, 2, &new).unwrap();
    assert!(new.exists());
    assert_eq!(list(tmp.path()).len(), 3);
}

#[test]
fn dates_are_right() {
    assert_eq!(stamp(0), "1970-01-01-000000");
    assert_eq!(stamp(951_782_400), "2000-02-29-000000");
    assert_eq!(stamp(NOW), "2026-12-27-153012");
    for secs in (0..5_000_000_000).step_by(7_654_321) {
        assert_eq!(read_stamp(&stamp(secs)), Some(secs));
    }
    assert_eq!(read_stamp("2026-02-31-000000"), None);
    assert_eq!(read_stamp("ä026-02-31-000000"), None);
}

#[test]
fn other_files_are_no_backups() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("a.zip");
    fs::write(&file, "no zip").unwrap();
    assert!(matches!(contents(&file), Err(BackupError::Damaged)));
    for (list, newer) in [("{\"version\":2}", true), ("{", false)] {
        let mut zip = ZipWriter::new(File::create(&file).unwrap());
        zip.start_file(LIST, SimpleFileOptions::default()).unwrap();
        zip.write_all(list.as_bytes()).unwrap();
        zip.finish().unwrap();
        let error = contents(&file).unwrap_err();
        assert_eq!(matches!(error, BackupError::Newer), newer);
    }
}
