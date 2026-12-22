use crate::engine::*;
use image::{Rgb, RgbImage};
use std::{fs, sync::Arc};

fn solid_doc(width: u32, height: u32, color: [u8; 3]) -> Doc {
    Arc::new(RgbImage::from_pixel(width, height, Rgb(color)))
}

fn assert_images_close(actual: &RgbImage, expected: &RgbImage, tolerance: u8, context: &str) {
    assert_eq!(
        actual.dimensions(),
        expected.dimensions(),
        "{context}: dimensions differ"
    );
    for (expected_pixel, actual_pixel) in expected.pixels().zip(actual.pixels()) {
        for channel in 0..3 {
            let diff = actual_pixel[channel].abs_diff(expected_pixel[channel]);
            assert!(
                diff <= tolerance,
                "{context}: channel {channel} differs by {diff}: got {actual_pixel:?}, expected {expected_pixel:?}"
            );
        }
    }
}

fn mean_abs_diff(actual: &RgbImage, expected: &RgbImage) -> f64 {
    assert_eq!(actual.dimensions(), expected.dimensions());
    let mut sum = 0u64;
    let mut count = 0u64;
    for (actual_pixel, expected_pixel) in actual.pixels().zip(expected.pixels()) {
        for channel in 0..3 {
            sum += actual_pixel[channel].abs_diff(expected_pixel[channel]) as u64;
            count += 1;
        }
    }
    sum as f64 / count as f64
}

fn color_block_image() -> RgbImage {
    let colors = [
        Rgb([220, 40, 40]),
        Rgb([40, 180, 60]),
        Rgb([40, 70, 220]),
        Rgb([235, 220, 50]),
    ];
    let mut image = RgbImage::new(64, 48);
    for y in 0..48 {
        for x in 0..64 {
            let quadrant = usize::from(x >= 32) + 2 * usize::from(y >= 24);
            image.put_pixel(x, y, colors[quadrant]);
        }
    }
    image
}

fn interior_sample_points() -> Vec<(u32, u32)> {
    let mut points = Vec::new();
    for &(ox, oy) in &[(0u32, 0u32), (32, 0), (0, 24), (32, 24)] {
        for &dy in &[8u32, 12, 16] {
            for &dx in &[10u32, 16, 22] {
                points.push((ox + dx, oy + dy));
            }
        }
    }
    points
}

#[test]
fn rotate_90_swaps_dimensions_and_maps_pixels() {
    let source = RgbImage::from_fn(5, 3, |x, y| {
        Rgb([(x * 40) as u8, (y * 70) as u8, (x * 10 + y * 20) as u8])
    });

    let rotated = rotate(&source, 90.0);

    assert_eq!(rotated.dimensions(), (3, 5));
    for y in 0..rotated.height() {
        for x in 0..rotated.width() {
            let expected = *source.get_pixel(y, source.height() - 1 - x);
            let actual = *rotated.get_pixel(x, y);
            for channel in 0..3 {
                let diff = actual[channel].abs_diff(expected[channel]);
                assert!(
                    diff <= 1,
                    "rotate 90 mismatch at ({x},{y}) channel {channel}: got {actual:?}, expected {expected:?}"
                );
            }
        }
    }
}

#[test]
fn deskew_recovers_synthetic_line_angle() {
    let (width, height) = (800u32, 600u32);
    let mut image = RgbImage::from_pixel(width, height, Rgb([255, 255, 255]));
    let expected_deg = 3.0f32;
    let slope = expected_deg.to_radians().tan();
    let cx = width as f32 / 2.0;
    let cy = height as f32 / 2.0;

    for x in 50..750u32 {
        let y = cy - slope * (x as f32 - cx);
        image.put_pixel(x, y.round() as u32, Rgb([0, 0, 0]));
    }

    let angle = deskew(&image);

    assert!(
        (angle - expected_deg).abs() <= 0.25,
        "deskew returned {angle}, expected about {expected_deg}"
    );
}

#[test]
fn deskew_blank_image_returns_zero() {
    let image = RgbImage::from_pixel(200, 100, Rgb([255, 255, 255]));
    assert_eq!(deskew(&image), 0.0);
}

#[test]
fn save_writes_two_page_pdf() {
    let tmp = tempfile::tempdir().unwrap();
    let pages = vec![
        solid_doc(80, 60, [200, 30, 30]),
        solid_doc(40, 50, [30, 60, 200]),
    ];

    let path = save(tmp.path(), &pages, "pdf", 150).unwrap();

    assert!(path.exists());
    assert_eq!(path.extension().and_then(|e| e.to_str()), Some("pdf"));

    let bytes = fs::read(&path).unwrap();
    let text = String::from_utf8_lossy(&bytes);

    assert!(text.starts_with("%PDF-1.4"));
    assert!(text.contains("/Type /Catalog"));
    assert!(text.contains("/Type /Pages /Count 2"));
    assert!(text.contains("/Kids [3 0 R 6 0 R ]"));
    assert_eq!(text.matches("/Type /Page /Parent 2 0 R").count(), 2);
    assert_eq!(text.matches("/Subtype /Image").count(), 2);
    assert!(text.contains("/MediaBox [0 0 38.4000 28.8000]"));
    assert!(text.contains("/MediaBox [0 0 19.2000 24.0000]"));
    assert!(text.contains("startxref"));
    assert!(text.trim_end().ends_with("%%EOF"));
}

#[test]
fn save_generates_unique_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let pages = vec![solid_doc(16, 16, [10, 20, 30])];

    let first = save(tmp.path(), &pages, "png", 300).unwrap();
    let second = save(tmp.path(), &pages, "png", 300).unwrap();
    let third = save(tmp.path(), &pages, "png", 300).unwrap();

    assert_ne!(first, second);
    assert_ne!(second, third);
    assert_ne!(first, third);

    for path in [&first, &second, &third] {
        assert!(path.exists());
        assert_eq!(path.extension().and_then(|e| e.to_str()), Some("png"));
        assert_eq!(load(path).unwrap().dimensions(), (16, 16));
    }
}

#[test]
fn save_places_file_in_current_date_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let pages = vec![solid_doc(8, 8, [255, 255, 255])];

    let before = chrono::Local::now().format("%d-%m-%Y").to_string();
    let path = save(tmp.path(), &pages, "png", 300).unwrap();
    let after = chrono::Local::now().format("%d-%m-%Y").to_string();

    let parent = path.parent().unwrap();
    assert!(
        parent == tmp.path().join(&before) || parent == tmp.path().join(&after),
        "unexpected date folder: {}",
        parent.display()
    );
    assert!(parent.is_dir());

    let name = path.file_name().unwrap().to_string_lossy();
    assert!(name.starts_with("Скан_"));
    assert!(name.ends_with(".png"));
}

#[test]
fn image_formats_roundtrip() {
    let tmp = tempfile::tempdir().unwrap();
    let source = color_block_image();
    let doc = Arc::new(source.clone());

    for (ext, tolerance) in [("png", 0u8), ("bmp", 0), ("tiff", 0), ("webp", 2)] {
        let path = save(tmp.path(), std::slice::from_ref(&doc), ext, 150).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(path.extension().and_then(|e| e.to_str()), Some(ext));
        assert_images_close(&loaded, &source, tolerance, &format!("{ext} roundtrip"));
    }

    let gif_path = save(tmp.path(), std::slice::from_ref(&doc), "gif", 150).unwrap();
    let gif_loaded = load(&gif_path).unwrap();
    assert_images_close(&gif_loaded, &source, 32, "gif roundtrip");

    let jpeg_path = save(tmp.path(), std::slice::from_ref(&doc), "jpg", 150).unwrap();
    let jpeg_loaded = load(&jpeg_path).unwrap();
    assert_eq!(jpeg_loaded.dimensions(), source.dimensions());
    for (x, y) in interior_sample_points() {
        let expected = *source.get_pixel(x, y);
        let actual = *jpeg_loaded.get_pixel(x, y);
        for channel in 0..3 {
            let diff = actual[channel].abs_diff(expected[channel]);
            assert!(
                diff <= 20,
                "jpeg roundtrip mismatch at ({x},{y}) channel {channel}: got {actual:?}, expected {expected:?}"
            );
        }
    }
    let mean_error = mean_abs_diff(&jpeg_loaded, &source);
    assert!(
        mean_error <= 8.0,
        "jpeg roundtrip mean absolute error too large: {mean_error}"
    );
}
