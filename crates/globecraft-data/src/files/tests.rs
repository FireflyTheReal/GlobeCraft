use super::*;
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
#[test]
fn jobs_preserve_order_snapshot_inputs_and_wake_after_success_and_failure() {
    let fixture = Fixture(std::env::temp_dir().join(format!(
        "globecraft-file-jobs-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    std::fs::create_dir_all(&fixture.0).unwrap();
    let runtime = crate::runtime::ServiceRuntime::new().unwrap();
    let (wake_tx, wakes) = mpsc::channel();
    let (jobs, results) = FileJobs::new(runtime.handle(), move || {
        let _ = wake_tx.send(());
    });
    let kml = fixture.0.join("saved/marks.kml");
    let mut marks = Places::default();
    marks.push(globecraft_core::placemark::Placemark {
        name: "Saved snapshot".into(),
        desc: "".into(),
        lat: 20.0,
        lon: 30.0,
        ..Default::default()
    });
    jobs.save_kml(kml.clone(), &marks).unwrap();
    *marks.roots[0].name_mut() = "Edited later".into();
    jobs.open_kml(kml.clone(), Lang::En).unwrap();
    jobs.open_kml(fixture.0.join("missing.kml"), Lang::En)
        .unwrap();
    assert!(matches!(
        results
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
            .result,
        Ok(FileOutcome::KmlSaved { .. })
    ));
    let FileOutcome::KmlLoaded {
        path, placemarks, ..
    } = results
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .result
        .unwrap()
    else {
        panic!("ordered KML load");
    };
    assert_eq!(path, kml);
    assert_eq!(placemarks.first().unwrap().name, "Saved snapshot");
    assert!(
        results
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
            .result
            .is_err()
    );
    for _ in 0..3 {
        wakes.recv_timeout(Duration::from_secs(10)).unwrap();
    }
    assert!(!jobs.is_busy());
}

fn fixture() -> Fixture {
    let path = std::env::temp_dir().join(format!(
        "globecraft-explorer-jobs-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
    ));
    std::fs::create_dir_all(&path).unwrap();
    Fixture(path)
}

#[test]
fn repeated_screenshots_never_overwrite_and_keep_their_pixels() {
    let fixture = fixture();
    let requested = fixture.0.join("new-folder/globecraft_123.png");
    std::fs::create_dir_all(requested.parent().unwrap()).unwrap();
    std::fs::write(&requested, b"existing screenshot").unwrap();
    let occupied = requested.with_file_name("globecraft_123_1.png");
    std::fs::write(&occupied, b"another existing screenshot").unwrap();
    let pixels = [10, 20, 30, 255, 40, 50, 60, 128];
    for suffix in [2, 3] {
        let mut strips = ScreenshotStrips::create_as(&requested, 2, 1, "Credits", false).unwrap();
        strips.write_rows(&pixels).unwrap();
        let path = strips.finish().unwrap();
        assert_eq!(
            path,
            requested.with_file_name(format!("globecraft_123_{suffix}.png"))
        );
        let image = image::open(&path).unwrap().to_rgba8();
        assert_eq!(image.dimensions(), (2, 1));
        assert_eq!(image.as_raw(), &pixels);
    }
    assert_eq!(std::fs::read(&requested).unwrap(), b"existing screenshot");
    assert_eq!(
        std::fs::read(&occupied).unwrap(),
        b"another existing screenshot"
    );
    // A file cannot serve as the destination directory; report the I/O failure.
    assert!(matches!(
        ScreenshotStrips::create_as(&occupied.join("shot.png"), 2, 1, "Credits", false),
        Err(crate::Error::Io(_))
    ));
}

#[test]
fn restore_reopens_sources_in_order_prunes_missing_and_retains_other_errors() {
    let fixture = fixture();
    let session = fixture.0.join("open-kml.json");
    let mut paths = Vec::new();
    // A single restoration job supports more documents than the queue capacity.
    for index in 0..PENDING_FILE_JOBS + 2 {
        let extension = if index % 2 == 0 { "kml" } else { "kmz" };
        let path = fixture.0.join(format!("{index}.{extension}"));
        let mut places = Places::default();
        places.push(globecraft_core::placemark::Placemark {
            name: format!("Source {index}"),
            desc: String::new(),
            lat: index as f64,
            lon: 0.0,
            ..Default::default()
        });
        crate::kml::save_kml(path.to_str().unwrap(), &places).unwrap();
        paths.push(path);
    }
    paths.insert(1, fixture.0.join("missing.kml"));
    paths.insert(2, fixture.0.join("missing.kmz"));
    paths.push(paths[0].clone());
    let unreadable = fixture.0.join("directory.kml");
    std::fs::create_dir(&unreadable).unwrap();
    paths.push(unreadable.clone());
    std::fs::write(&session, serde_json::to_vec(&paths).unwrap()).unwrap();
    let runtime = crate::runtime::ServiceRuntime::new().unwrap();
    let (wake_tx, wakes) = mpsc::channel();
    let (jobs, results) = FileJobs::new(runtime.handle(), move || {
        let _ = wake_tx.send(());
    });
    jobs.reserve()
        .unwrap()
        .send(Job::Restore(session, Lang::En));
    let FileOutcome::KmlRestored { files } = results
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .result
        .unwrap()
    else {
        panic!("restored KML sources");
    };
    assert_eq!(files.len(), PENDING_FILE_JOBS + 3);
    for (index, file) in files.iter().take(PENDING_FILE_JOBS + 2).enumerate() {
        assert_eq!(
            file.result.as_ref().unwrap().first().unwrap().name,
            format!("Source {index}")
        );
    }
    let failed = files.last().unwrap();
    assert_eq!(failed.path, unreadable);
    assert!(matches!(failed.result, Err(crate::Error::Io(_))));
    wakes.recv_timeout(Duration::from_secs(10)).unwrap();
}

#[test]
fn restore_accepts_a_missing_session_but_reports_corrupt_lists() {
    let fixture = fixture();
    let session = fixture.0.join("open-kml.json");
    assert!(
        matches!(Job::Restore(session.clone(), Lang::En).run().unwrap(),
        FileOutcome::KmlRestored { files } if files.is_empty())
    );
    std::fs::write(&session, "invalid JSON").unwrap();
    assert!(matches!(
        Job::Restore(session, Lang::En).run(),
        Err(crate::Error::Json(_))
    ));
}

#[test]
fn planet_jobs_preserve_original_encoded_assets_after_source_files_are_deleted() {
    let fixture = fixture();
    let texture = fixture.0.join("texture.jpg");
    let sky = fixture.0.join("sky.png");
    image::RgbImage::from_pixel(3, 2, image::Rgb([80, 120, 160]))
        .save(&texture)
        .unwrap();
    image::RgbaImage::from_pixel(2, 1, image::Rgba([1, 2, 3, 128]))
        .save(&sky)
        .unwrap();
    let texture_bytes = std::fs::read(&texture).unwrap();
    let sky_bytes = std::fs::read(&sky).unwrap();
    let original = fixture.0.join("original.earthplanet");
    crate::planet::save_planet(
        &original,
        "Original",
        texture.to_str().unwrap(),
        sky.to_str().unwrap(),
    )
    .unwrap();
    let runtime = crate::runtime::ServiceRuntime::new().unwrap();
    let (wake_tx, wakes) = mpsc::channel();
    let (jobs, results) = FileJobs::new(runtime.handle(), move || {
        let _ = wake_tx.send(());
    });
    jobs.open_planet(original).unwrap();
    let FileOutcome::PlanetLoaded { planet } = results
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .result
        .unwrap()
    else {
        panic!("loaded planet");
    };
    std::fs::remove_file(texture).unwrap();
    std::fs::remove_file(sky).unwrap();
    let saved = fixture.0.join("saved.earthplanet");
    jobs.save_planet(PlanetSave {
        path: saved.clone(),
        name: "Renamed".into(),
        texture: ImageSource::Encoded(planet.assets.texture),
        sky: Some(ImageSource::Encoded(planet.assets.sky)),
    })
    .unwrap();
    assert!(
        matches!(results.recv_timeout(Duration::from_secs(10)).unwrap().result,
        Ok(FileOutcome::PlanetSaved { path }) if path == saved)
    );
    let loaded = crate::planet::load_planet(&saved).unwrap();
    assert_eq!(loaded.name, "Renamed");
    assert_eq!(*loaded.assets.texture, texture_bytes);
    assert_eq!(*loaded.assets.sky, sky_bytes);
    assert_eq!(loaded.planet.dimensions(), (3, 2));
    assert_eq!(loaded.sky.unwrap().get_pixel(0, 0).0, [1, 2, 3, 128]);
    for _ in 0..2 {
        wakes.recv_timeout(Duration::from_secs(10)).unwrap();
    }
}

struct ReleaseWorker(Option<mpsc::Sender<()>>);
impl Drop for ReleaseWorker {
    fn drop(&mut self) {
        if let Some(sender) = self.0.take() {
            let _ = sender.send(());
        }
    }
}

#[test]
fn image_jobs_queue_without_waiting_for_the_file_worker_and_wake_on_failure() {
    let fixture = fixture();
    let path = fixture.0.join("image.png");
    image::RgbaImage::from_pixel(2, 1, image::Rgba([9, 8, 7, 255]))
        .save(&path)
        .unwrap();
    let runtime = crate::runtime::ServiceRuntime::new().unwrap();
    let (release_tx, release_rx) = mpsc::channel();
    let release = ReleaseWorker(Some(release_tx));
    let (started_tx, started) = mpsc::channel();
    runtime.spawn(async move {
        crate::cpu::run(crate::cpu::Service::Files, move || {
            started_tx.send(()).unwrap();
            release_rx.recv().unwrap();
            Ok(())
        })
        .await
        .unwrap();
    });
    started.recv_timeout(Duration::from_secs(10)).unwrap();
    let (wake_tx, wakes) = mpsc::channel();
    let (jobs, results) = FileJobs::new(runtime.handle(), move || {
        let _ = wake_tx.send(());
    });
    jobs.load_image(ImageTarget::Planet, ImageSource::Path(path))
        .unwrap();
    jobs.load_image(
        ImageTarget::Sky,
        ImageSource::Encoded(Arc::new(vec![1, 2, 3])),
    )
    .unwrap();
    assert!(matches!(results.try_recv(), Err(mpsc::TryRecvError::Empty)));
    drop(release);
    let FileOutcome::ImageLoaded { target, image } = results
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .result
        .unwrap()
    else {
        panic!("decoded image");
    };
    assert_eq!(target, ImageTarget::Planet);
    assert_eq!(image.pixels.get_pixel(0, 0).0, [9, 8, 7, 255]);
    let failed = results.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(failed.kind, FileKind::Image(ImageTarget::Sky));
    assert!(matches!(failed.result, Err(crate::Error::Image(_))));
    for _ in 0..2 {
        wakes.recv_timeout(Duration::from_secs(10)).unwrap();
    }
}

#[test]
fn screenshot_credits_are_written_as_the_source_text() {
    let fixture = fixture();
    let path = fixture.0.join("credited.png");
    let mut strips = ScreenshotStrips::create_as(&path, 1, 1, crate::sky::CREDIT, false).unwrap();
    strips.write_rows(&[10, 20, 30, 255]).unwrap();
    strips.finish().unwrap();
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()))
        .read_info()
        .unwrap();
    let metadata = &decoder.info().utf8_text;
    assert_eq!(metadata[0].keyword, "Source");
    assert_eq!(metadata[0].get_text().unwrap(), crate::sky::CREDIT);
}

#[test]
fn a_png_written_in_strips_reads_back_whole_and_a_dropped_one_is_removed() {
    let fixture = fixture();
    let path = fixture.0.join("strips.png");
    let (width, height) = (3_u32, 4_u32);
    let pixels: Vec<u8> = (0..width * height * 4).map(|i| i as u8).collect();
    let mut strips = ScreenshotStrips::create_as(&path, width, height, "Credits", false).unwrap();
    let row = width as usize * 4;
    strips.write_rows(&pixels[..row * 3]).unwrap();
    strips.write_rows(&pixels[row * 3..]).unwrap();
    assert_eq!(strips.finish().unwrap(), path);
    let mut decoder =
        png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()))
            .read_info()
            .unwrap();
    let mut buffer = vec![0; decoder.output_buffer_size().unwrap()];
    decoder.next_frame(&mut buffer).unwrap();
    assert_eq!(buffer, pixels);
    // The name is taken now, so the next one gets a suffix; dropping it unfinished
    // deletes the partial file.
    let mut partial = ScreenshotStrips::create_as(&path, width, height, "Credits", false).unwrap();
    let partial_path = partial.path().to_path_buf();
    assert_ne!(partial_path, path);
    partial.write_rows(&pixels[..row]).unwrap();
    drop(partial);
    assert!(!partial_path.exists());
    assert!(path.exists());
}

#[test]
fn a_screenshot_is_lossless_webp_with_its_credits_where_ffmpeg_can() {
    if !crate::ffmpeg::has_webp() {
        println!("skipped: no ffmpeg with WebP here");
        return;
    }
    let fixture = fixture();
    let requested = fixture.0.join("shot.png");
    let (width, height) = (5_u32, 3_u32);
    let pixels: Vec<u8> = (0..width * height * 4)
        .map(|i| (i * 37 % 251) as u8)
        .collect();
    let credits = "Imagery © Esri & <friends>";
    let mut strips = ScreenshotStrips::create(&requested, width, height, credits).unwrap();
    let row = width as usize * 4;
    strips.write_rows(&pixels[..row]).unwrap();
    strips.write_rows(&pixels[row..]).unwrap();
    let path = strips.finish().unwrap();
    assert_eq!(path, requested.with_extension("webp"));
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(
        &bytes[12..16],
        b"VP8X",
        "the extended header metadata needs"
    );
    let image = image::load_from_memory(&bytes).unwrap().to_rgba8();
    assert_eq!(image.dimensions(), (width, height));
    assert_eq!(image.as_raw(), &pixels, "lossless, alpha too");
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("<dc:source>Imagery © Esri &amp; &lt;friends&gt;</dc:source>"));
    // Dropped unfinished, the partial picture goes.
    let mut partial = ScreenshotStrips::create(&requested, width, height, credits).unwrap();
    let partial_path = partial.path().to_path_buf();
    partial.write_rows(&pixels[..row]).unwrap();
    drop(partial);
    assert!(!partial_path.exists());
    assert!(path.exists());
}
