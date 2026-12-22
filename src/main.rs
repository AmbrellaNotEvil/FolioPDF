#![cfg_attr(windows, windows_subsystem = "windows")]
mod archive;
mod engine;
mod paperless;
#[cfg(test)]
mod tests;
use eframe::egui::*;
use engine::*;
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, mpsc},
};
const BLUE: Color32 = Color32::from_rgb(28, 92, 201);
const INK: Color32 = Color32::from_rgb(26, 44, 69);
struct Page {
    a: Doc,
    old: Vec<Doc>,
    tex: TextureHandle,
}
fn texture(c: &Context, a: &Doc) -> TextureHandle {
    let b = if a.width().max(a.height()) > 2400 {
        image::DynamicImage::ImageRgb8((**a).clone())
            .thumbnail(2400, 2400)
            .into_rgb8()
    } else {
        (**a).clone()
    };
    c.load_texture(
        "page",
        ColorImage::from_rgb([b.width() as _, b.height() as _], &b),
        TextureOptions::LINEAR,
    )
}
enum Done {
    Add(Vec<Doc>),
    Edit(Doc),
    Saved(PathBuf),
    Connected(paperless::Settings),
    Queued(Option<PathBuf>, String),
}
struct App {
    archive: archive::Archive,
    pages: Vec<Page>,
    idx: usize,
    base: PathBuf,
    config: PathBuf,
    ext: &'static str,
    dpi: u32,
    angle: f32,
    zoom: f32,
    crop: bool,
    rect: Option<Rect>,
    start: Pos2,
    msg: String,
    job: Option<mpsc::Receiver<Result<Done>>>,
    dirty: bool,
    exit: bool,
    confirm: bool,
    settings: bool,
    last: Option<PathBuf>,
}
impl App {
    fn new(c: &Context) -> Self {
        let mut style = Style::default();
        style.visuals = Visuals::light();
        style.visuals.panel_fill = Color32::WHITE;
        style.visuals.override_text_color = Some(INK);
        style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(235, 240, 247);
        style.spacing.button_padding = vec2(12., 9.);
        style.spacing.item_spacing = vec2(7., 8.);
        for t in [TextStyle::Button, TextStyle::Body] {
            style.text_styles.insert(t, FontId::proportional(15.));
        }
        c.set_style(style);
        let home = PathBuf::from(
            std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .unwrap_or_default(),
        );
        let config = home.join(".folio-path");
        let base = fs::read_to_string(&config)
            .ok()
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or(home.join("Folio"));
        let mut app = Self {
            archive: archive::Archive::new(home.join(".folio-paperless")),
            pages: vec![],
            idx: 0,
            base,
            config,
            ext: "pdf",
            dpi: 300,
            angle: 0.,
            zoom: 1.,
            crop: false,
            rect: None,
            start: Pos2::ZERO,
            msg: "Готово к работе".into(),
            job: None,
            dirty: false,
            exit: false,
            confirm: false,
            settings: false,
            last: None,
        };
        let paths = std::env::args_os().skip(1).map(PathBuf::from).collect();
        app.import(c, paths);
        app
    }
    fn reset(&mut self) {
        self.angle = 0.;
        self.zoom = 1.;
        self.crop = false;
        self.rect = None;
    }
    fn run(&mut self, c: &Context, msg: &str, f: impl FnOnce() -> Result<Done> + Send + 'static) {
        if self.job.is_some() {
            return;
        }
        self.msg = msg.into();
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        let c = c.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f());
            c.request_repaint();
        });
    }
    fn import(&mut self, c: &Context, paths: Vec<PathBuf>) {
        if !paths.is_empty() {
            self.run(c, "Открываю изображения…", move || {
                paths
                    .iter()
                    .map(|p| load(p))
                    .collect::<Result<_>>()
                    .map(Done::Add)
            })
        }
    }
    fn poll(&mut self, c: &Context) {
        let Some(rx) = &self.job else { return };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => {
                c.request_repaint_after(std::time::Duration::from_millis(100));
                return;
            }
            Err(_) => Err("Операция прервана".into()),
        };
        self.job = None;
        self.msg = "Готово".into();
        match result {
            Err(e) => {
                self.msg = e.clone();
                rfd::MessageDialog::new()
                    .set_title("Folio")
                    .set_description(e)
                    .show();
            }
            Ok(Done::Connected(cfg)) => {
                self.archive.connected(cfg);
                self.msg = "Paperless подключён".into();
            }
            Ok(Done::Queued(local, msg)) => {
                self.archive.refresh();
                self.archive.title.clear();
                self.dirty = false;
                self.last = local.and_then(|p| p.parent().map(PathBuf::from));
                self.msg = msg;
            }
            Ok(Done::Saved(p)) => {
                self.dirty = self.ext != "pdf" && self.pages.len() > 1;
                self.msg = format!("Сохранено   {}", p.display());
                self.last = p.parent().map(PathBuf::from)
            }
            Ok(Done::Add(v)) => {
                self.idx = self.pages.len();
                for a in v {
                    self.pages.push(Page {
                        tex: texture(c, &a),
                        a,
                        old: vec![],
                    })
                }
                self.reset();
                self.dirty = true
            }
            Ok(Done::Edit(a)) => {
                let p = &mut self.pages[self.idx];
                p.tex = texture(c, &a);
                p.old.push(std::mem::replace(&mut p.a, a));
                if p.old.len() > 6 {
                    p.old.remove(0);
                }
                self.reset();
                self.dirty = true
            }
        }
    }
    fn scan(&mut self, c: &Context) {
        let dpi = self.dpi;
        self.run(c, "Сканирование…", move || {
            scan(dpi).map(|a| Done::Add(vec![a]))
        })
    }
    fn open(&mut self, c: &Context) {
        if let Some(paths) = rfd::FileDialog::new()
            .add_filter(
                "Изображения",
                &["jpg", "jpeg", "png", "tiff", "tif", "webp", "bmp", "gif"],
            )
            .pick_files()
        {
            self.import(c, paths)
        }
    }
}
fn primary(ui: &mut Ui, s: &str) -> bool {
    ui.add(Button::new(RichText::new(s).color(Color32::WHITE).strong()).fill(BLUE))
        .clicked()
}
fn frame() -> Frame {
    Frame::new()
        .inner_margin(14)
        .fill(Color32::WHITE)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(207, 216, 228)))
}
impl eframe::App for App {
    fn update(&mut self, c: &Context, _: &mut eframe::Frame) {
        self.poll(c);
        self.archive.update(c, &mut self.msg, self.job.is_none());
        if c.input(|i| i.viewport().close_requested())
            && !self.exit
            && (self.dirty || self.job.is_some())
        {
            c.send_viewport_cmd(ViewportCommand::CancelClose);
            self.confirm = true;
        }
        if self.confirm {
            Window::new("Закрыть Folio?")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(c, |u| {
                    u.label("Несохранённые страницы и изменения будут потеряны.");
                    u.horizontal(|u| {
                        if u.button("Продолжить работу").clicked() {
                            self.confirm = false
                        }
                        if u.button("Выйти").clicked() {
                            self.exit = true;
                            c.send_viewport_cmd(ViewportCommand::Close)
                        }
                    });
                });
        }
        let busy = self.job.is_some() || self.confirm;
        if !busy {
            self.import(
                c,
                c.input(|i| {
                    i.raw
                        .dropped_files
                        .iter()
                        .filter_map(|f| f.path.clone())
                        .collect()
                }),
            )
        }
        let count = self.pages.len();
        TopBottomPanel::top("bar").frame(frame()).show(c, |u| {
            if busy {
                u.disable()
            }
            u.horizontal_centered(|u| {
                u.set_height(38.);
                u.label(RichText::new("Folio").size(27.).strong().color(BLUE));
                u.add_space(16.);
                if primary(u, "Сканировать") {
                    self.scan(c)
                }
                if u.button("Открыть…").clicked() {
                    self.open(c)
                }
                if u.button("Настройки").clicked() {
                    self.settings = !self.settings
                }
                u.with_layout(Layout::right_to_left(Align::Center), |u| {
                    u.add_enabled_ui(count > 0 && !self.crop && self.angle == 0., |u| {
                        let remote = self.ext == "pdf" && self.archive.active();
                        let label = if remote {
                            if self.archive.cfg.mode == paperless::Mode::Both {
                                "Сохранить и отправить"
                            } else {
                                "В Paperless"
                            }
                        } else {
                            "Сохранить"
                        };
                        if u.add_enabled_ui(!remote || !self.archive.running(), |u| {
                            primary(u, label)
                        })
                        .inner
                        {
                            if remote {
                                self.queue_pdf(c, self.archive.cfg.mode == paperless::Mode::Both);
                                return;
                            }
                            let ext = self.ext;
                            let pages = if ext == "pdf" {
                                self.pages.iter().map(|p| p.a.clone()).collect()
                            } else {
                                vec![self.pages[self.idx].a.clone()]
                            };
                            let dir = self.base.clone();
                            let dpi = self.dpi;
                            self.run(c, "Сохраняю…", move || {
                                save(&dir, &pages, ext, dpi).map(Done::Saved)
                            });
                        }
                    });
                    ComboBox::from_id_salt("format")
                        .selected_text(self.ext.to_uppercase())
                        .width(82.)
                        .show_ui(u, |u| {
                            for s in ["pdf", "jpg", "jpeg", "png", "tiff", "bmp", "webp"] {
                                u.selectable_value(&mut self.ext, s, s.to_uppercase());
                            }
                        });
                    u.label(if self.ext == "pdf" {
                        "Все страницы"
                    } else {
                        "Текущая страница"
                    });
                });
            });
        });
        self.archive_window(c, busy);
        if self.settings {
            Window::new("Настройки")
                .open(&mut self.settings)
                .resizable(false)
                .show(c, |u| {
                    u.label("Папка для документов");
                    u.label(self.base.display().to_string());
                    if u.button("Выбрать папку…").clicked() {
                        if let Some(p) = rfd::FileDialog::new().pick_folder() {
                            match fs::write(&self.config, p.to_string_lossy().as_bytes()) {
                                Ok(_) => self.base = p,
                                Err(e) => self.msg = e.to_string(),
                            }
                        }
                    }
                    u.label("При сохранении создаётся папка ДД-ММ-ГГГГ.");
                    u.separator();
                    if u.button("Настроить Paperless-ngx…").clicked() {
                        self.archive.open = true;
                    }
                });
        }
        TopBottomPanel::bottom("status")
            .frame(Frame::new().fill(Color32::WHITE).inner_margin(9))
            .show(c, |u| {
                u.horizontal(|u| {
                    if u.button(format!("Paperless · {}", self.archive.pending()))
                        .clicked()
                    {
                        self.archive.open = true;
                    }
                    if self.job.is_some() || self.archive.running() {
                        u.spinner();
                    }
                    if let Some(p) = &self.last {
                        if u.link("Открыть папку").clicked() {
                            let _ = std::process::Command::new(if cfg!(windows) {
                                "explorer"
                            } else if cfg!(target_os = "macos") {
                                "open"
                            } else {
                                "xdg-open"
                            })
                            .arg(p)
                            .spawn();
                        }
                    }
                    u.add(Label::new(&self.msg).truncate());
                });
            });
        SidePanel::left("pages")
            .exact_width(164.)
            .resizable(false)
            .frame(frame())
            .show(c, |u| {
                if busy {
                    u.disable()
                }
                u.heading(format!("Страницы   {count}"));
                u.add_space(8.);
                ScrollArea::vertical().show(u, |u| {
                    for i in 0..count {
                        let t = self.pages[i].tex.clone();
                        let sz = t.size_vec2();
                        let sz = sz * (125. / sz.x).min(149. / sz.y);
                        let r = u.vertical_centered(|u| {
                            if u.add(ImageButton::new((t.id(), sz)).selected(i == self.idx))
                                .clicked()
                            {
                                self.idx = i;
                                self.reset()
                            }
                            u.label(format!("{}", i + 1));
                        });
                        if r.response.clicked() {
                            self.idx = i;
                            self.reset()
                        }
                    }
                    if u.button("+  Добавить").clicked() {
                        self.open(c)
                    }
                });
            });
        SidePanel::right("edit")
            .exact_width(232.)
            .resizable(false)
            .frame(frame())
            .show(c, |u| {
                if busy {
                    u.disable()
                }
                ScrollArea::vertical().show(u, |u| {
                    u.heading("Сканер");
                    u.label(if cfg!(windows) {
                        "Устройство WIA"
                    } else {
                        "Устройство SANE"
                    });
                    u.horizontal(|u| {
                        for d in [150, 300, 600] {
                            u.selectable_value(&mut self.dpi, d, d.to_string());
                        }
                        u.label("dpi");
                    });
                    #[cfg(target_os = "macos")]
                    if u.button("Захват изображений…").clicked() {
                        let _ = std::process::Command::new("open")
                            .args(["-a", "Image Capture"])
                            .spawn();
                    }
                    u.add_space(9.);
                    u.separator();
                    u.heading("Правка");
                    if self.pages.is_empty() {
                        u.disable()
                    }
                    let a = self
                        .pages
                        .get(self.idx)
                        .map(|p| p.a.clone())
                        .unwrap_or_else(|| Arc::new(image::RgbImage::new(1, 1)));
                    u.horizontal(|u| {
                        for (s, d) in [("−90°", -90.), ("+90°", 90.)] {
                            if u.button(s).clicked() {
                                let b = a.clone();
                                self.run(c, "Поворот…", move || {
                                    Ok(Done::Edit(Arc::new(rotate(&b, d))))
                                })
                            }
                        }
                    });
                    if u.button("Выровнять по тексту").clicked() {
                        self.angle = deskew(&a);
                        self.crop = false;
                        self.msg = format!(
                            "Поправка {:+.1}°. Проверьте угол и примените поворот.",
                            self.angle
                        )
                    }
                    u.horizontal(|u| {
                        u.label("Угол");
                        if u.add(
                            DragValue::new(&mut self.angle)
                                .speed(0.1)
                                .range(-360.0..=360.0)
                                .suffix("°"),
                        )
                        .changed()
                        {
                            self.crop = false
                        }
                        if u.button("Сброс").clicked() {
                            self.angle = 0.
                        }
                    });
                    if self.angle != 0. && primary(u, "Применить поворот") {
                        let b = a.clone();
                        let d = self.angle;
                        self.run(c, "Поворот…", move || {
                            Ok(Done::Edit(Arc::new(rotate(&b, d))))
                        })
                    }
                    if u.toggle_value(&mut self.crop, "Обрезка").changed() {
                        self.rect = None;
                        self.angle = 0.;
                        self.zoom = 1.
                    }
                    if self.crop {
                        u.label("Выделите область мышью.");
                        if let Some(r) = self.rect {
                            if primary(u, "Обрезать выделение") {
                                let b = a.clone();
                                self.run(c, "Обрезка…", move || {
                                    let (w, h) = (b.width() as f32, b.height() as f32);
                                    let x = (r.left() * w) as u32;
                                    let y = (r.top() * h) as u32;
                                    Ok(Done::Edit(Arc::new(
                                        image::imageops::crop_imm(
                                            &*b,
                                            x,
                                            y,
                                            ((r.right() * w).ceil() as u32 - x).max(1),
                                            ((r.bottom() * h).ceil() as u32 - y).max(1),
                                        )
                                        .to_image(),
                                    )))
                                })
                            }
                        }
                    }
                    u.separator();
                    u.heading("Изображение");
                    for (i, s) in ["Оттенки серого", "Чёрно-белый", "Повысить контраст"]
                        .iter()
                        .enumerate()
                    {
                        if u.button(*s).clicked() {
                            let b = a.clone();
                            self.run(c, "Обработка…", move || {
                                let mut out = (*b).clone();
                                for p in out.pixels_mut() {
                                    let [r, g, b] = p.0;
                                    let v = ((r as u32 * 30 + g as u32 * 59 + b as u32 * 11) / 100)
                                        as u8;
                                    match i {
                                        0 => p.0 = [v; 3],
                                        1 => p.0 = [if v > 155 { 255 } else { 0 }; 3],
                                        _ => {
                                            for k in &mut p.0 {
                                                *k = ((*k as f32 - 128.) * 1.35 + 128.) as u8
                                            }
                                        }
                                    }
                                }
                                Ok(Done::Edit(Arc::new(out)))
                            })
                        }
                    }
                    u.separator();
                    if u.add_enabled(
                        self.pages.get(self.idx).is_some_and(|p| !p.old.is_empty()),
                        Button::new("Отменить правку"),
                    )
                    .clicked()
                    {
                        let p = &mut self.pages[self.idx];
                        p.a = p.old.pop().unwrap();
                        p.tex = texture(c, &p.a);
                        self.dirty = true;
                        self.reset()
                    }
                    u.horizontal(|u| {
                        for (s, d) in [("Выше", -1), ("Ниже", 1)] {
                            let j = self.idx.wrapping_add_signed(d);
                            if u.add_enabled(j < count, Button::new(s)).clicked() {
                                self.pages.swap(self.idx, j);
                                self.idx = j;
                                self.dirty = true
                            }
                        }
                    });
                    if u.button("Удалить страницу").clicked()
                        && rfd::MessageDialog::new()
                            .set_title("Удалить страницу?")
                            .set_buttons(rfd::MessageButtons::YesNo)
                            .show()
                            == rfd::MessageDialogResult::Yes
                    {
                        self.pages.remove(self.idx);
                        self.idx = self.idx.min(self.pages.len().saturating_sub(1));
                        self.dirty = !self.pages.is_empty();
                        self.reset();
                    }
                });
            });
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(227, 233, 241))
                    .inner_margin(16),
            )
            .show(c, |u| {
                if busy {
                    u.disable()
                }
                let Some(p) = self.pages.get(self.idx) else {
                    u.vertical_centered(|u| {
                        u.add_space(u.available_height() * 0.32);
                        let (r, _) = u.allocate_exact_size(vec2(84., 98.), Sense::hover());
                        let q = u.painter();
                        q.rect_filled(r, 5., Color32::WHITE);
                        for (i, w) in [32., 54., 54., 37.].iter().enumerate() {
                            q.rect_filled(
                                Rect::from_min_size(
                                    r.min + vec2(15., 18. + i as f32 * 14.),
                                    vec2(*w, 4.),
                                ),
                                2.,
                                if i == 0 {
                                    BLUE
                                } else {
                                    Color32::from_rgb(177, 194, 214)
                                },
                            );
                        }
                        q.line_segment(
                            [
                                r.left_bottom() + vec2(-9., -15.),
                                r.right_bottom() + vec2(9., -15.),
                            ],
                            Stroke::new(3.0_f32, BLUE),
                        );
                        u.add_space(12.);
                        u.label(RichText::new("Новый документ").size(24.).strong());
                        u.label("Отсканируйте лист или перетащите сюда изображения.");
                        u.add_space(8.);
                        if primary(u, "Сканировать страницу") {
                            self.scan(c)
                        }
                    });
                    return;
                };
                let t = p.tex.clone();
                u.horizontal(|u| {
                    u.label(format!(
                        "{} / {}     {} × {} px",
                        self.idx + 1,
                        self.pages.len(),
                        p.a.width(),
                        p.a.height()
                    ));
                    if !self.crop {
                        if u.button("−").clicked() {
                            self.zoom = (self.zoom / 1.25).max(0.5)
                        }
                        if u.button("+").clicked() {
                            self.zoom = (self.zoom * 1.25).min(6.)
                        }
                        if u.button("Вписать").clicked() {
                            self.zoom = 1.
                        }
                    }
                });
                let avail = u.available_size() - vec2(14., 14.);
                let sz = t.size_vec2();
                let rad = self.angle.to_radians();
                let (s, b) = rad.sin_cos();
                let bounds = sz * b.abs() + vec2(sz.y, sz.x) * s.abs();
                let scale = (avail.x / bounds.x).min(avail.y / bounds.y) * self.zoom;
                ScrollArea::both().drag_to_scroll(!self.crop).show(u, |u| {
                    let (area, _) =
                        u.allocate_exact_size(avail.max(bounds * scale), Sense::hover());
                    let r = Rect::from_center_size(area.center(), sz * scale);
                    Image::new((t.id(), r.size()))
                        .rotate(rad, vec2(0.5, 0.5))
                        .paint_at(u, r);
                    if self.crop {
                        let resp = u.interact(r, u.id().with("crop"), Sense::drag());
                        if resp.drag_started() {
                            self.start = c
                                .input(|i| i.pointer.press_origin())
                                .unwrap_or(r.min)
                                .clamp(r.min, r.max)
                        }
                        if resp.dragged() {
                            if let Some(end) = resp.interact_pointer_pos() {
                                let rect = Rect::from_two_pos(self.start, end.clamp(r.min, r.max));
                                if rect.width() > 2. && rect.height() > 2. {
                                    self.rect = Some(Rect::from_min_max(
                                        ((rect.min - r.min) / r.size()).to_pos2(),
                                        ((rect.max - r.min) / r.size()).to_pos2(),
                                    ))
                                }
                            }
                        }
                        if let Some(v) = self.rect {
                            let rr = Rect::from_min_max(
                                r.min + v.min.to_vec2() * r.size(),
                                r.min + v.max.to_vec2() * r.size(),
                            );
                            u.painter().rect_filled(
                                rr,
                                0.,
                                Color32::from_rgba_unmultiplied(25, 100, 255, 36),
                            );
                            u.painter().rect_stroke(
                                rr,
                                0.,
                                Stroke::new(2.0_f32, BLUE),
                                StrokeKind::Inside,
                            );
                        }
                    }
                });
            });
    }
}
fn main() -> eframe::Result {
    eframe::run_native(
        "Folio — Сканирование документов",
        eframe::NativeOptions {
            viewport: ViewportBuilder::default()
                .with_inner_size([1160., 780.])
                .with_min_inner_size([1000., 620.]),
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    )
}
