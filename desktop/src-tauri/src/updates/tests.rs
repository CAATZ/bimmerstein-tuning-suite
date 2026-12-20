use super::*;

// The real offline signing tool creates a temporary signer in memory. The "installer"
// is inert data. Nothing in these tests opens a browser, a socket or a subprocess
// for installation.
#[cfg(windows)]
fn fixture() -> (tempfile::TempDir, Build) {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("mock release");
    let ok = std::process::Command::new("pwsh")
        .args([
            "-NoProfile",
            "-File",
            "../../tools/New-UpdateFixture.ps1",
            "-Destination",
        ])
        .arg(&dir)
        .args(["-Version", "0.2.0-beta.10"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status()
        .unwrap();
    assert!(ok.success());
    let key = fs::read_to_string(dir.join("public.txt")).unwrap();
    let build = Build {
        platform: "windows-x64",
        installed: false,
        current: "0.2.0-beta.2",
        cache: root.path().join("Update cache"),
        keys: parse_keys(key.trim()),
        source: Source::Fixture(dir),
    };
    (root, build)
}

#[test]
fn beta_versions_and_routing_are_strict() {
    assert!(version("0.2.0-beta.10").unwrap() > version("0.2.0-beta.9").unwrap());
    assert!(version("0.2.0").unwrap() > version("0.2.0-beta.10").unwrap());
    for invalid in [
        "0.2.0+other",
        "0.2.0-beta.01",
        "0.2.0b1",
        "../suite.exe",
        "0.2.0-rc.2",
    ] {
        assert!(version(invalid).is_err());
    }
    for bad in [
        "http://github.com/file",
        "https://github.com.invalid/file",
        "https://user@github.com/file",
        "https://example.org/file",
        "https://github.com:8443/s",
        "file:///updates.json",
    ] {
        assert!(github_url(bad).is_err());
    }
    assert!(github_url(FEED).is_ok());
    assert!(github_url("https://release-assets.githubusercontent.com/abc?a=1").is_ok());
    assert!(parse_keys("nonsense").is_empty());
}

#[cfg(windows)]
#[test]
fn signed_local_upgrade_selects_only_the_matching_artifact() {
    let (_root, mut build) = fixture();
    let Source::Fixture(dir) = &build.source else {
        unreachable!()
    };
    let raw = fs::read(dir.join("windows.json")).unwrap();
    let package = build.select(&raw).unwrap().unwrap();
    assert_eq!(
        package.filename,
        "BimmerStein-Tuning-Suite-0.2.0-beta.10-windows-x64.zip"
    );
    let mut changed: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    changed["payload"] = BASE64_STANDARD.encode(b"{}").into();
    assert!(
        build
            .select(&serde_json::to_vec(&changed).unwrap())
            .unwrap_err()
            .contains("signature")
    );
    assert!(build.select(&vec![0; MAX_FEED + 1]).is_err());
    build.current = "0.2.0-beta.10";
    assert!(build.select(&raw).unwrap().is_none());
    build.current = "0.2.0";
    assert!(build.select(&raw).unwrap().is_none());
    build.current = "0.2.0-beta.2";
    build.platform = "windows-x86";
    assert!(build.select(&raw).is_err());
    build.installed = true;
    for platform in [
        "windows-x64",
        "windows-x86",
        "win7-x86-experimental",
        "win7-x64-experimental",
    ] {
        build.platform = platform;
        let package = build.select(&raw).unwrap().unwrap();
        assert!(
            package
                .filename
                .ends_with(&format!("-{platform}-Setup.exe"))
        );
    }
    let service = Service::with_build(build);
    service.run(false).unwrap();
    service.run(true).unwrap();
    assert_eq!(service.status().phase, Phase::Ready);
    assert!(
        service.prepare_launch().is_err(),
        "fixtures must never start Setup"
    );
    service.launch_pending().unwrap();
}

#[cfg(windows)]
#[test]
fn download_is_atomic_cancellable_and_rechecks_the_cache() {
    let (_root, build) = fixture();
    let Source::Fixture(dir) = build.source.clone() else {
        unreachable!()
    };
    let cache = build.cache.clone();
    let service = Service::with_build(build);
    service.run(false).unwrap();
    let info = service.status();
    assert_eq!(info.phase, Phase::Available);
    let name = info.filename.unwrap();
    let artifact = dir.join(&name);
    let bytes = fs::read(&artifact).unwrap();
    let saved = cache.join(name);
    for bad in [
        vec![0; bytes.len()],
        vec![0; bytes.len() + 1],
        vec![0; bytes.len() - 1],
    ] {
        fs::write(&artifact, bad).unwrap();
        assert!(service.run(true).is_err());
        assert_eq!(service.status().phase, Phase::Error);
        assert_eq!(fs::read_dir(&cache).unwrap().count(), 1); // signed manifest only
    }
    fs::write(&artifact, &bytes).unwrap();
    service.begin(true).unwrap();
    assert!(service.begin(false).is_err());
    service.cancel();
    service.work(true).unwrap();
    assert_eq!(service.status().phase, Phase::Cancelled);
    assert_eq!(fs::read_dir(&cache).unwrap().count(), 1);
    service.run(true).unwrap();
    assert_eq!(service.status().phase, Phase::Ready);
    assert_eq!(service.status().received, info.size);
    assert_eq!(fs::read(&saved).unwrap(), bytes);
    assert!(service.prepare_launch().is_err());
    fs::remove_file(&artifact).unwrap();
    service.run(false).unwrap();
    assert_eq!(service.status().phase, Phase::Ready);
    fs::write(&saved, vec![0; bytes.len()]).unwrap();
    assert!(service.verified_path().is_err());
    service.run(false).unwrap();
    assert_eq!(service.status().phase, Phase::Available);
    assert!(service.run(true).is_err());
}

#[cfg(windows)]
#[test]
fn verified_path_revokes_changed_or_missing_download_and_allows_retry() {
    let (_root, mut build) = fixture();
    for installed in [false, true] {
        build.installed = installed;
        let service = Service::with_build(build.clone());
        service.run(false).unwrap();
        service.run(true).unwrap();
        let ready = service.status();
        let path = build.cache.join(ready.filename.as_ref().unwrap());
        for removed in [true, false] {
            if removed {
                fs::remove_file(&path).unwrap();
            } else {
                fs::write(&path, vec![0; ready.size as usize]).unwrap();
            }
            let error = service.verified_path().unwrap_err();
            let retry = service.status();
            assert_eq!(retry.phase, Phase::Available);
            assert_eq!(retry.received, 0);
            assert_eq!(retry.error.as_ref(), Some(&error));
            assert_eq!(retry.filename, ready.filename);
            assert_eq!(retry.version, ready.version);
            assert_eq!(retry.size, ready.size);
            service.run(true).unwrap();
            assert!(service.status().error.is_none());
            assert_eq!(service.status().phase, Phase::Ready);
            assert!(service.verified_path().is_ok());
        }
    }
}

#[cfg(windows)]
#[test]
fn restart_reverifies_metadata_signature_package_and_running_version() {
    let (_root, mut build) = fixture();
    let service = Service::with_build(build.clone());
    service.run(false).unwrap();
    let restarted = Service::with_build(build.clone());
    assert_eq!(restarted.status().phase, Phase::Available);
    restarted.run(true).unwrap();
    let name = restarted.status().filename.unwrap();
    let cache = build.cache.clone();
    let Source::Fixture(dir) = &build.source else {
        unreachable!()
    };
    fs::remove_file(dir.join("windows.json")).unwrap();
    fs::remove_file(dir.join(&name)).unwrap();
    let restart = || Service::with_build(build.clone()).status().phase;
    assert_eq!(restart(), Phase::Ready);
    fs::write(cache.join(name), b"changed").unwrap();
    assert_eq!(restart(), Phase::Available);
    build.current = "0.2.0-beta.10";
    assert_eq!(
        Service::with_build(build.clone()).status().phase,
        Phase::Idle
    );
    build.current = "0.2.0-beta.2";
    build.keys[0][30] ^= 1;
    assert_eq!(
        Service::with_build(build.clone()).status().phase,
        Phase::Idle
    );
    build.keys[0][30] ^= 1;
    fs::write(cache.join("windows.json"), b"invalid").unwrap();
    assert_eq!(Service::with_build(build).status().phase, Phase::Idle);
}

#[cfg(windows)]
#[test]
fn offline_refresh_retains_the_offer_and_revalidates_the_download() {
    let (_root, build) = fixture();
    let Source::Fixture(dir) = &build.source else {
        unreachable!()
    };
    let service = Service::with_build(build.clone());
    service.run(false).unwrap();
    let offered = service.status();
    assert_eq!(offered.phase, Phase::Available);
    fs::remove_file(dir.join("windows.json")).unwrap();
    service.begin(false).unwrap();
    assert_eq!(service.status().version, offered.version);
    assert!(service.work(false).is_err());
    let offline = service.status();
    assert_eq!(offline.phase, Phase::Available);
    assert_eq!(offline.version, offered.version);
    assert!(offline.error.is_some());
    service.run(true).unwrap();
    assert!(service.run(false).is_err());
    let cached = service.status();
    assert_eq!(cached.phase, Phase::Ready);
    assert_eq!(cached.received, offered.size);
    assert!(cached.error.is_some());
    fs::write(build.cache.join(cached.filename.unwrap()), b"truncated").unwrap();
    assert!(service.run(false).is_err());
    assert_eq!(service.status().phase, Phase::Available);
    assert_eq!(service.status().received, 0);
    fs::write(dir.join("windows.json"), b"untrusted").unwrap();
    assert!(service.run(false).is_err());
    assert_eq!(service.status().phase, Phase::Error);
    assert!(service.status().version.is_none());
}
