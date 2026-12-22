use super::*;
use paperless::{Item, Mode, Settings};
use std::time::{Duration, Instant};
pub(super) struct Archive {
    pub root: PathBuf,
    pub cfg: Settings,
    pub open: bool,
    server: String,
    token: String,
    pub title: String,
    items: Vec<Item>,
    next: Instant,
    worker: Option<mpsc::Receiver<Result<Vec<Item>>>>,
    notice: String,
}
impl Archive {
    pub fn new(root: PathBuf) -> Self {
        let cfg = Settings::read(&root);
        let (items, notice) = match paperless::read(&root) {
            Ok(v) => (v, String::new()),
            Err(e) => (vec![], e),
        };
        Self {
            root,
            server: cfg.server.clone(),
            cfg,
            open: false,
            token: String::new(),
            title: String::new(),
            items,
            next: Instant::now(),
            worker: None,
            notice,
        }
    }
    pub fn refresh(&mut self) {
        match paperless::read(&self.root) {
            Ok(v) => self.items = v,
            Err(e) => self.notice = e,
        }
        self.next = Instant::now();
    }
    pub fn connected(&mut self, cfg: Settings) {
        self.cfg = cfg;
        self.server = self.cfg.server.clone();
        self.token.clear();
        self.notice = "Подключено. Справочники обновлены.".into();
        self.refresh();
    }
    pub fn enabled(&self) -> bool {
        !self.cfg.server.is_empty()
    }
    pub fn active(&self) -> bool {
        self.enabled() && self.cfg.mode != Mode::Local
    }
    pub fn pending(&self) -> usize {
        self.items.iter().filter(|i| !i.done).count()
    }
    pub fn running(&self) -> bool {
        self.worker.is_some()
    }
    pub fn update(&mut self, c: &Context, msg: &mut String, idle: bool) {
        if let Some(rx) = &self.worker {
            let result = match rx.try_recv() {
                Ok(r) => r,
                Err(mpsc::TryRecvError::Empty) => {
                    c.request_repaint_after(Duration::from_millis(250));
                    return;
                }
                Err(_) => Err("Синхронизация прервана".into()),
            };
            self.worker = None;
            let mut delay = 60;
            match result {
                Ok(items) => {
                    self.items = items;
                    if self.items.iter().any(|i| {
                        i.server == self.cfg.server && i.task.is_some() && !i.done && !i.blocked
                    }) {
                        delay = 8
                    }
                    if let Some(i) = self
                        .items
                        .iter()
                        .find(|i| i.server == self.cfg.server && !i.done)
                        .or_else(|| self.items.iter().find(|i| i.server == self.cfg.server))
                    {
                        self.notice = i.status.clone();
                    }
                }
                Err(e) => self.notice = e,
            }
            *msg = format!("Paperless · {}", self.notice);
            self.next = Instant::now() + Duration::from_secs(delay);
        }
        if !self.enabled()
            || !self
                .items
                .iter()
                .any(|i| i.server == self.cfg.server && !i.done && !i.blocked)
        {
            return;
        }
        let delay = self.next.saturating_duration_since(Instant::now());
        if !delay.is_zero() || !idle {
            c.request_repaint_after(delay.max(Duration::from_millis(300)));
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.worker = Some(rx);
        let root = self.root.clone();
        let server = self.cfg.server.clone();
        let ctx = c.clone();
        std::thread::spawn(move || {
            let _ = tx.send(paperless::sync(&root, &server));
            ctx.request_repaint();
        });
    }
}
fn select(u: &mut Ui, label: &str, value: &mut Option<u64>, options: &[(u64, String)]) {
    let s = options
        .iter()
        .find(|v| Some(v.0) == *value)
        .map(|v| v.1.as_str())
        .unwrap_or("Не задано");
    u.vertical(|u| {
        u.label(label);
        ComboBox::from_id_salt(label)
            .width(210.)
            .selected_text(s)
            .show_ui(u, |u| {
                u.selectable_value(value, None, "Не задано");
                for (id, name) in options {
                    u.selectable_value(value, Some(*id), name);
                }
            });
    });
}
impl App {
    pub fn queue_pdf(&mut self, c: &Context, keep: bool) {
        let pages: Vec<_> = self.pages.iter().map(|p| p.a.clone()).collect();
        if pages.is_empty() || self.archive.running() || self.job.is_some() {
            return;
        }
        let a = &self.archive;
        let root = a.root.clone();
        let cfg = a.cfg.clone();
        let title = a.title.clone();
        let dpi = self.dpi;
        let base = keep.then(|| self.base.clone());
        self.run(c, "Готовлю PDF…", move || {
            cfg.store(&root)?;
            let (local, msg) =
                paperless::enqueue(&root, &cfg, &pages, dpi, &title, base.as_deref())?;
            Ok(Done::Queued(local, msg))
        });
    }
    pub fn archive_window(&mut self, c: &Context, busy: bool) {
        let mut open = self.archive.open;
        if !open {
            return;
        }
        let mut connect = None;
        let mut send = false;
        Window::new("Paperless-ngx").frame(Frame::window(&c.style()).fill(Color32::WHITE).inner_margin(16)).default_pos(pos2(260.,90.)).open(&mut open).default_width(510.).resizable(true).vscroll(true).show(c,|u|{
 let a=&mut self.archive;
 u.set_min_width(458.);
 u.visuals_mut().extreme_bg_color=Color32::from_rgb(235,240,247);
 if busy{u.disable()}
 u.horizontal(|u|{u.heading("Подключение");if a.running(){u.spinner();u.label("Обновление…");}});
 u.label("Адрес сервера");
 if u.add(TextEdit::singleline(&mut a.server).desired_width(f32::INFINITY).hint_text("https://paperless.example.com")).changed(){a.token.clear();}
 u.label("API-токен");
 u.add(TextEdit::singleline(&mut a.token).password(true).desired_width(f32::INFINITY).hint_text("Оставьте пустым для сохранённого токена"));
 let same=a.enabled()&&paperless::normalize(&a.server).ok().as_ref()==Some(&a.cfg.server);
 u.add_enabled_ui(!a.running(),|u|{
 u.horizontal(|u|{
 if primary(u,"Проверить и подключить"){
 let mut cfg=if same{a.cfg.clone()}else{Settings::default()};cfg.server=a.server.clone();
 connect=Some((cfg,std::mem::take(&mut a.token),a.root.clone()));
 }
 if same&&u.button("Отключить").clicked(){
 let empty=Settings::default();
 match paperless::forget(&a.cfg.server).and_then(|_|empty.store(&a.root)){
 Ok(())=>{a.cfg=empty;a.token.clear();a.server.clear();a.notice="Токен удалён. Очередь приостановлена.".into()},Err(e)=>a.notice=e}
 }
 });
 });
 if !a.notice.is_empty(){u.colored_label(BLUE,&a.notice);}
 if !same||!a.enabled(){u.label("Токен хранится в системной связке ключей. Для подключения по сети нужен HTTPS.");}
 else{
 u.separator();u.heading("При сохранении PDF");
 let mut cfg=a.cfg.clone();
 u.horizontal_wrapped(|u|{
 u.selectable_value(&mut cfg.mode,Mode::Local,"Только локально");
 u.selectable_value(&mut cfg.mode,Mode::Remote,"Только Paperless");
 u.selectable_value(&mut cfg.mode,Mode::Both,"Локально + Paperless");
 });
 u.label("Изображения сохраняются только локально. PDF хранится в очереди до подтверждения сервера.");
 u.add(TextEdit::singleline(&mut a.title).desired_width(f32::INFINITY).hint_text("Название следующего документа (необязательно)"));
 u.horizontal_top(|u|{select(u,"Тип документа",&mut cfg.kind,&cfg.lists[1]);select(u,"Корреспондент",&mut cfg.who,&cfg.lists[2]);});
 ComboBox::from_id_salt("paperless_tags").width(300.).selected_text(format!("Теги по умолчанию · {}",cfg.tags.len())).show_ui(u,|u|{
 for(id,name)in &cfg.lists[0]{let mut checked=cfg.tags.contains(id);if u.checkbox(&mut checked,name).changed(){if checked{cfg.tags.push(*id)}else{cfg.tags.retain(|v|v!=id)}}}
 });
 if cfg.mode!=a.cfg.mode||cfg.tags!=a.cfg.tags||cfg.kind!=a.cfg.kind||cfg.who!=a.cfg.who{
 match cfg.store(&a.root){Ok(())=>a.cfg=cfg,Err(e)=>a.notice=e}
 }
 u.add_enabled_ui(!a.running()&&!self.pages.is_empty()&&!self.crop&&self.angle==0.,|u|{
 send=primary(u,"Отправить все страницы в Paperless");
 });
 }
 u.separator();
 u.horizontal(|u|{u.heading(format!("Очередь · {}",a.pending()));if u.add_enabled(!a.running()&&same,Button::new("Обновить")).clicked(){a.refresh()}});
 if a.items.is_empty(){u.label("Здесь появятся отправленные документы.");}
 let running=a.running();let mut retry=None;
 for i in &a.items{
 u.group(|u|{
 u.strong(if i.title.is_empty(){format!("Folio-{}",&i.hash[..12])}else{i.title.clone()});
 u.label(format!("{} · {}",i.server,i.status));
 if let Some(url)=i.link(){if u.link("Открыть в Paperless").clicked(){if webbrowser::open(&url).is_err(){a.notice="Не удалось открыть браузер".into()}}}
 if i.blocked&&i.server==a.cfg.server&&same&&!running&&u.button("Повторить отправку…").clicked(){retry=Some(i.hash.clone())}
 });
 }
 if let Some(hash)=retry{
 if rfd::MessageDialog::new().set_title("Повторная отправка").set_description("Проверьте, нет ли уже документа в архиве. Отправить PDF повторно?").set_buttons(rfd::MessageButtons::YesNo).show()==rfd::MessageDialogResult::Yes{
 match paperless::retry(&a.root,&hash){Ok(())=>a.refresh(),Err(e)=>a.notice=e}
 }}
 });
        self.archive.open = open;
        if !open {
            self.archive.token.clear();
        }
        if let Some((cfg, token, root)) = connect {
            self.run(c, "Проверяю подключение…", move || {
                let cfg = cfg.connect(&token)?;
                cfg.store(&root)?;
                Ok(Done::Connected(cfg))
            });
        } else if send {
            self.queue_pdf(c, self.archive.cfg.mode == Mode::Both)
        }
    }
}
