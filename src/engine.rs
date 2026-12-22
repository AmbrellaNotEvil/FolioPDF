use chrono::Local;
use image::{ImageFormat, Rgb, RgbImage};
use std::{
    fs,
    io::{self, Seek, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
};
pub type Doc = Arc<RgbImage>;
pub type Result<T> = std::result::Result<T, String>;
pub fn load(path: &Path) -> Result<Doc> {
    let mut d = image::ImageReader::open(path)
        .map_err(err)?
        .with_guessed_format()
        .map_err(err)?
        .decode()
        .map_err(err)?;
    if d.color().has_alpha() {
        let mut a = d.to_rgba8();
        for p in a.pixels_mut() {
            let v = p[3] as u32;
            for c in &mut p.0[..3] {
                *c = 255 - ((255 - *c as u32) * v / 255) as u8;
            }
        }
        d = a.into();
    }
    Ok(Arc::new(d.into_rgb8()))
}
pub fn err(e: impl ToString) -> String {
    e.to_string()
}
pub fn rotate(a: &RgbImage, deg: f32) -> RgbImage {
    let (s, c) = deg.to_radians().sin_cos();
    let (w, h) = (a.width() as f32, a.height() as f32);
    let (nw, nh) = (
        (w * c.abs() + h * s.abs()).round() as u32,
        (h * c.abs() + w * s.abs()).round() as u32,
    );
    RgbImage::from_fn(nw, nh, |x, y| {
        let (u, v) = (
            x as f32 + 0.5 - nw as f32 / 2.,
            y as f32 + 0.5 - nh as f32 / 2.,
        );
        let (x, y) = (u * c + v * s + w / 2. - 0.5, v * c - u * s + h / 2. - 0.5);
        if x < -0.5 || y < -0.5 || x >= w - 0.5 || y >= h - 0.5 {
            return Rgb([255; 3]);
        }
        let (x, y) = (x.max(0.), y.max(0.));
        let (i, j) = (x as u32, y as u32);
        let (k, l) = ((i + 1).min(a.width() - 1), (j + 1).min(a.height() - 1));
        let (f, g) = (x - i as f32, y - j as f32);
        Rgb(std::array::from_fn(|b| {
            let p = |i, j| a.get_pixel(i, j)[b] as f32;
            ((p(i, j) * (1. - f) + p(k, j) * f) * (1. - g) + (p(i, l) * (1. - f) + p(k, l) * f) * g)
                .round() as u8
        }))
    })
}
pub fn deskew(a: &RgbImage) -> f32 {
    let a = image::imageops::thumbnail(
        a,
        900.min(a.width()),
        ((a.height() as f64 * 900. / a.width() as f64).min(a.height() as f64)).max(1.) as u32,
    );
    let points: Vec<_> = a
        .enumerate_pixels()
        .filter(|(_, _, p)| p.0.iter().map(|&v| v as u16).sum::<u16>() < 420)
        .map(|(x, y, _)| (x as f32, y as f32))
        .collect();
    if points.len() < 50 {
        return 0.;
    }
    let mut best = (0u64, 0.);
    for i in -80..=80 {
        let angle = i as f32 / 10.;
        let t = angle.to_radians().tan();
        let mut rows = vec![0u64; a.height() as usize + 300];
        for &(x, y) in &points {
            rows[(y + t * x + 140.).round() as usize] += 1
        }
        let score = rows.iter().map(|v| v * v).sum();
        if score > best.0 {
            best = (score, angle)
        }
    }
    best.1
}
fn pdf(f: &mut fs::File, pages: &[Doc], dpi: u32) -> io::Result<()> {
    let mut offsets = vec![];
    macro_rules! obj {
        ($id:expr,$body:expr) => {{
            offsets.push(f.stream_position()?);
            writeln!(f, "{} 0 obj\n{}\nendobj", $id, $body)?;
        }};
    }
    writeln!(f, "%PDF-1.4")?;
    obj!(1, "<< /Type /Catalog /Pages 2 0 R >>");
    let kids = (0..pages.len())
        .map(|i| format!("{} 0 R ", 3 + i * 3))
        .collect::<String>();
    obj!(
        2,
        format!("<< /Type /Pages /Count {} /Kids [{kids}] >>", pages.len())
    );
    for (i, a) in pages.iter().enumerate() {
        let id = 3 + i * 3;
        let (w, h) = (
            a.width() as f64 * 72. / dpi as f64,
            a.height() as f64 * 72. / dpi as f64,
        );
        obj!(
            id,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.4} {h:.4}] /Resources << /XObject << /Im {} 0 R >> >> /Contents {} 0 R >>",
                id + 2,
                id + 1
            )
        );
        let content = format!("q {w:.4} 0 0 {h:.4} 0 0 cm /Im Do Q");
        obj!(
            id + 1,
            format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            )
        );
        let mut data = vec![];
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, 95)
            .encode_image(a.as_ref())
            .map_err(io::Error::other)?;
        offsets.push(f.stream_position()?);
        writeln!(
            f,
            "{} 0 obj\n<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream",
            id + 2,
            a.width(),
            a.height(),
            data.len()
        )?;
        f.write_all(&data)?;
        writeln!(f, "\nendstream\nendobj")?;
    }
    let start = f.stream_position()?;
    let n = offsets.len() + 1;
    writeln!(f, "xref\n0 {n}\n0000000000 65535 f ")?;
    for o in offsets {
        writeln!(f, "{o:010} 00000 n ")?
    }
    writeln!(
        f,
        "trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF"
    )
}
pub fn save(base: &Path, pages: &[Doc], ext: &str, dpi: u32) -> Result<PathBuf> {
    let now = Local::now();
    let dir = base.join(now.format("%d-%m-%Y").to_string());
    fs::create_dir_all(&dir).map_err(err)?;
    let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(err)?;
    if ext == "pdf" {
        pdf(tmp.as_file_mut(), pages, dpi).map_err(err)?
    } else {
        pages[0]
            .write_to(
                tmp.as_file_mut(),
                ImageFormat::from_extension(ext).ok_or("Формат неизвестен")?,
            )
            .map_err(err)?
    }
    tmp.as_file().sync_all().map_err(err)?;
    for i in 1..10000 {
        let p = dir.join(format!("Скан_{}_{i:02}.{ext}", now.format("%H-%M-%S")));
        match tmp.persist_noclobber(&p) {
            Ok(_) => return Ok(p),
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => tmp = e.file,
            Err(e) => return Err(err(e)),
        }
    }
    Err("Слишком много файлов".into())
}
pub fn scan(dpi: u32) -> Result<Doc> {
    let dir = tempfile::tempdir().map_err(err)?;
    let path = dir.path().join("scan.bmp");
    #[cfg(windows)]
    let result = Command::new("powershell.exe")
        .args(["-NoProfile", "-STA", "-Command", include_str!("scan.ps1")])
        .env("FOLIO_FILE", &path)
        .env("FOLIO_DPI", dpi.to_string())
        .output();
    #[cfg(not(windows))]
    let result = {
        let tool = [
            "/opt/homebrew/bin/scanimage",
            "/usr/local/bin/scanimage",
            "/usr/bin/scanimage",
        ]
        .into_iter()
        .find(|p| Path::new(p).exists())
        .unwrap_or("scanimage");
        let mut cmd = Command::new(tool);
        if let Ok(device) = std::env::var("FOLIO_DEVICE") {
            cmd.arg("-d").arg(device);
        }
        cmd.args([
            "--format=png",
            "--resolution",
            &dpi.to_string(),
            "--mode",
            "Color",
        ])
        .stdout(fs::File::create(&path).map_err(err)?)
        .output()
    };
    let r = result.map_err(|e| format!("Нет доступа к программе сканирования. {e}"))?;
    if !r.status.success() {
        return Err(format!(
            "Проверьте драйвер, USB и права доступа. {}",
            String::from_utf8_lossy(&r.stderr)
                .chars()
                .take(360)
                .collect::<String>()
        ));
    }
    load(&path)
}
