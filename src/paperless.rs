use crate::engine::{Doc, Result, err, save};
use reqwest::{
    Url,
    blocking::{Client, Response, multipart},
    header::{AUTHORIZATION, HeaderValue},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Default, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Local,
    Remote,
    Both,
}
#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Settings {
    pub server: String,
    pub mode: Mode,
    pub tags: Vec<u64>,
    pub kind: Option<u64>,
    pub who: Option<u64>,
    pub lists: [Vec<(u64, String)>; 3],
}
pub fn normalize(s: &str) -> Result<String> {
    let u = Url::parse(s.trim()).map_err(|_| "Введите полный адрес сервера")?;
    if !(u.scheme() == "https"
        || (u.scheme() == "http"
            && matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))))
        || u.host_str().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
    {
        return Err("Нужен адрес HTTPS без логина, пароля и параметров. HTTP разрешён только на этом компьютере.".into());
    }
    Ok(u.as_str().trim_end_matches('/').to_owned())
}
fn key(server: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(
        "Folio-Paperless",
        &format!("{:x}", Sha256::digest(server.as_bytes())),
    )
    .map_err(|_| "Хранилище паролей недоступно".into())
}
pub fn forget(server: &str) -> Result<()> {
    match key(server)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err("Не удалось удалить токен".into()),
    }
}
fn write_json(path: &Path, data: &impl Serialize) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap()).map_err(err)?;
    serde_json::to_writer(&mut tmp, data).map_err(err)?;
    tmp.as_file().sync_all().map_err(err)?;
    tmp.persist(path).map_err(err)?;
    Ok(())
}
pub fn setup(root: &Path) -> Result<()> {
    fs::create_dir_all(root).map_err(err)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(root, fs::Permissions::from_mode(0o700)).map_err(err)?;
    }
    Ok(())
}
impl Settings {
    pub fn read(root: &Path) -> Self {
        fs::read(root.join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn store(&self, root: &Path) -> Result<()> {
        setup(root)?;
        write_json(&root.join("settings.json"), self)
    }
    pub fn connect(mut self, token: &str) -> Result<Self> {
        self.server = normalize(&self.server)?;
        let api = Api::new(&self.server, token)?;
        for (i, name) in ["tags", "document_types", "correspondents"]
            .iter()
            .enumerate()
        {
            self.lists[i] = api.list(name)?
        }
        self.tags
            .retain(|id| self.lists[0].iter().any(|a| a.0 == *id));
        self.kind = self
            .kind
            .filter(|id| self.lists[1].iter().any(|a| a.0 == *id));
        self.who = self
            .who
            .filter(|id| self.lists[2].iter().any(|a| a.0 == *id));
        if !token.trim().is_empty() {
            key(&self.server)?.set_password(token.trim()).map_err(|_|"Соединение установлено, но системное хранилище не сохранило токен. Проверьте службу паролей.")?
        }
        Ok(self)
    }
}
struct Api {
    base: String,
    client: Client,
    auth: HeaderValue,
}
fn json(r: Response) -> Result<Value> {
    let status = r.status();
    if !status.is_success() {
        return Err(match status.as_u16() {
            401 | 403 => "Нет доступа. Проверьте токен и права пользователя".into(),
            413 => "Сервер отклонил размер PDF".into(),
            _ => format!("Paperless: HTTP {status}"),
        });
    }
    serde_json::from_reader(r.take(8 * 1024 * 1024))
        .map_err(|_| "Неверный ответ. Проверьте адрес Paperless-ngx".into())
}
fn rows(v: &Value) -> Result<&Vec<Value>> {
    v.get("results")
        .unwrap_or(v)
        .as_array()
        .ok_or("Ожидался список Paperless-ngx".into())
}
impl Api {
    fn new(server: &str, token: &str) -> Result<Self> {
        let base = normalize(server)?;
        let secret = if token.trim().is_empty() {
            key(&base)?
                .get_password()
                .map_err(|_| "Введите API-токен или разблокируйте хранилище паролей")?
        } else {
            token.trim().to_owned()
        };
        let mut auth =
            HeaderValue::from_str(&format!("Token {secret}")).map_err(|_| "Некорректный токен")?;
        auth.set_sensitive(true);
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(90))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(err)?;
        Ok(Self { base, client, auth })
    }
    fn get(&self, path: &str) -> Result<Value> {
        json(
            self.client
                .get(format!("{}/api/{path}", self.base))
                .header(AUTHORIZATION, self.auth.clone())
                .send()
                .map_err(|_| "Не удалось подключиться. Проверьте сеть и сертификат HTTPS")?,
        )
    }
    fn list(&self, name: &str) -> Result<Vec<(u64, String)>> {
        let mut list = vec![];
        for page in 1..=1000 {
            let v = self.get(&format!("{name}/?page_size=100&page={page}"))?;
            for row in rows(&v)? {
                list.push((
                    row["id"].as_u64().ok_or("Нет ID")?,
                    row["name"].as_str().ok_or("Нет названия")?.to_owned(),
                ))
            }
            if v["next"].is_null() {
                return Ok(list);
            }
        }
        Err("Слишком много страниц справочника".into())
    }
}
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Item {
    pub server: String,
    pub hash: String,
    pub title: String,
    pub tags: Vec<u64>,
    pub kind: Option<u64>,
    pub who: Option<u64>,
    pub task: Option<String>,
    pub document: Option<u64>,
    pub status: String,
    pub blocked: bool,
    pub done: bool,
}
impl Item {
    pub fn link(&self) -> Option<String> {
        Some(format!(
            "{}/documents/{}/details",
            normalize(&self.server).ok()?,
            self.document?
        ))
    }
    fn pdf(&self, root: &Path) -> PathBuf {
        root.join(format!("{}.pdf", self.hash))
    }
}
fn digest(p: &Path, server: &str) -> Result<String> {
    let mut hash = Sha256::new();
    hash.update(server.as_bytes());
    hash.update([0]);
    let mut file = fs::File::open(p).map_err(err)?;
    let mut buf = [0; 65536];
    loop {
        let n = file.read(&mut buf).map_err(err)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}
fn queue(root: &Path) -> PathBuf {
    root.join("queue.json")
}
pub fn read(root: &Path) -> Result<Vec<Item>> {
    match fs::read(queue(root)) {
        Ok(b) => {
            let items: Vec<Item> = serde_json::from_slice(&b).map_err(err)?;
            if items
                .iter()
                .any(|i| i.hash.len() != 64 || !i.hash.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                return Err("Повреждена очередь".into());
            }
            Ok(items)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(err(e)),
    }
}
fn lock(root: &Path) -> Result<fs::File> {
    setup(root)?;
    let f = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join("lock"))
        .map_err(err)?;
    f.try_lock()
        .map_err(|_| "Очередь уже открыта в другом окне")?;
    Ok(f)
}
pub fn enqueue(
    root: &Path,
    cfg: &Settings,
    pages: &[Doc],
    dpi: u32,
    title: &str,
    local: Option<&Path>,
) -> Result<(Option<PathBuf>, String)> {
    let _lock = lock(root)?;
    let mut items = read(root)?;
    let server = normalize(&cfg.server)?;
    let temp = tempfile::tempdir_in(root).map_err(err)?;
    let path = save(temp.path(), pages, "pdf", dpi)?;
    let hash = digest(&path, &server)?;
    let local_path = local
        .map(|base| save(base, pages, "pdf", dpi))
        .transpose()?;
    if items.iter().any(|i| i.hash == hash) {
        return Ok((
            local_path,
            "Этот PDF уже есть в очереди или отправлен".into(),
        ));
    }
    let item = Item {
        server,
        hash,
        title: title.trim().to_owned(),
        tags: cfg.tags.clone(),
        kind: cfg.kind,
        who: cfg.who,
        status: "В очереди".into(),
        ..Default::default()
    };
    let mut tmp = tempfile::NamedTempFile::new_in(root).map_err(err)?;
    std::io::copy(&mut fs::File::open(path).map_err(err)?, &mut tmp).map_err(err)?;
    tmp.flush().map_err(err)?;
    tmp.as_file().sync_all().map_err(err)?;
    tmp.persist(item.pdf(root)).map_err(err)?;
    items.insert(0, item);
    write_json(&queue(root), &items)?;
    Ok((local_path, "PDF добавлен в очередь".into()))
}
pub fn retry(root: &Path, hash: &str) -> Result<()> {
    let _lock = lock(root)?;
    let mut items = read(root)?;
    let i = items
        .iter_mut()
        .find(|i| i.hash == hash && i.blocked && !i.done)
        .ok_or("Запись изменилась")?;
    i.task = None;
    i.blocked = false;
    i.status = "В очереди".into();
    write_json(&queue(root), &items)
}
fn tick(root: &Path, items: &mut [Item], idx: usize, api: &Api) -> Result<()> {
    let item = &mut items[idx];
    if item.server != api.base || item.done || item.blocked {
        return Ok(());
    }
    if let Some(task) = &item.task {
        if !task.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err("Неверный идентификатор задачи".into());
        }
        let v = api.get(&format!("tasks/?task_id={task}"))?;
        let Some(row) = rows(&v)?
            .iter()
            .find(|r| r["task_id"].as_str() == Some(task))
        else {
            item.status = "Ожидается статус задачи".into();
            return Ok(());
        };
        match row["status"]
            .as_str()
            .map(str::to_ascii_uppercase)
            .as_deref()
        {
            Some("SUCCESS") => {
                item.done = true;
                item.document = row["related_document"]
                    .as_u64()
                    .or_else(|| row["related_document"].as_str()?.parse().ok())
                    .or_else(|| row["related_document_ids"][0].as_u64());
                item.status = "В архиве".into()
            }
            Some("FAILURE" | "REVOKED") => {
                item.blocked = true;
                item.status = format!(
                    "Ошибка обработки: {}",
                    row["result"]
                        .as_str()
                        .or_else(|| row["result_data"]["error_message"].as_str())
                        .unwrap_or("см. Paperless")
                        .chars()
                        .take(180)
                        .collect::<String>()
                )
            }
            _ => item.status = "Обработка в Paperless…".into(),
        }
        return Ok(());
    }
    let path = item.pdf(root);
    if digest(&path, &item.server)? != item.hash {
        return Err("Контрольная сумма PDF не совпадает".into());
    }
    let part = multipart::Part::file(path)
        .map_err(err)?
        .file_name(format!("Folio-{}.pdf", &item.hash[..12]))
        .mime_str("application/pdf")
        .map_err(err)?;
    let mut form = multipart::Form::new().part("document", part);
    if !item.title.is_empty() {
        form = form.text("title", item.title.clone())
    }
    for id in &item.tags {
        form = form.text("tags", id.to_string())
    }
    for (k, id) in [("document_type", item.kind), ("correspondent", item.who)] {
        if let Some(id) = id {
            form = form.text(k, id.to_string())
        }
    }
    // A crash after POST may leave a server-side task. Never repeat an ambiguous upload automatically.
    item.blocked = true;
    item.status = "Проверьте архив перед повтором".into();
    write_json(&queue(root), &items)?;
    let item = &mut items[idx];
    let r = api
        .client
        .post(format!("{}/api/documents/post_document/", api.base))
        .header(AUTHORIZATION, api.auth.clone())
        .multipart(form)
        .send();
    let r = match r {
        Ok(r) => r,
        Err(e) if e.is_connect() => {
            item.blocked = false;
            return Err("Нет соединения. Повтор через минуту".into());
        }
        Err(_) => return Err("Ответ не получен. Проверьте архив перед повтором".into()),
    };
    let v = json(r)?;
    let id = v
        .as_str()
        .or_else(|| v["task_id"].as_str())
        .filter(|s| !s.is_empty())
        .ok_or("Нет номера задачи. Проверьте архив")?;
    item.task = Some(id.to_owned());
    item.blocked = false;
    item.status = "Принято сервером".into();
    Ok(())
}
pub fn sync(root: &Path, server: &str) -> Result<Vec<Item>> {
    let api = Api::new(server, "")?;
    process(root, &api)
}
fn process(root: &Path, api: &Api) -> Result<Vec<Item>> {
    let _lock = lock(root)?;
    let mut items = read(root)?;
    for idx in 0..items.len() {
        if items[idx].server != api.base || items[idx].blocked || items[idx].done {
            continue;
        }
        if let Err(e) = tick(root, &mut items, idx, api) {
            items[idx].status = e;
        }
        write_json(&queue(root), &items)?;
        if items[idx].done {
            let _ = fs::remove_file(items[idx].pdf(root));
        }
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
        sync::Arc,
        thread,
    };
    fn mock(
        responses: Vec<(&'static str, &'static str)>,
    ) -> (Api, thread::JoinHandle<Vec<Vec<u8>>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut api = Api::new(
            &format!("http://{}/paperless", l.local_addr().unwrap()),
            "test-only",
        )
        .unwrap();
        api.client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let t = thread::spawn(move || {
            let mut bodies = vec![];
            for (start, body) in responses {
                let (mut stream, _) = l.accept().unwrap();
                let mut input = BufReader::new(&stream);
                let mut line = String::new();
                input.read_line(&mut line).unwrap();
                assert!(line.starts_with(start), "{line}");
                let mut len = 0;
                let mut auth = false;
                loop {
                    line.clear();
                    assert_ne!(input.read_line(&mut line).unwrap(), 0);
                    if line == "\r\n" {
                        break;
                    }
                    let h = line.to_ascii_lowercase();
                    if let Some(v) = h.strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap()
                    }
                    if h.trim() == "authorization: token test-only" {
                        auth = true
                    }
                }
                assert!(auth);
                let mut data = vec![0; len];
                input.read_exact(&mut data).unwrap();
                bodies.push(data);
                write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).unwrap();
            }
            bodies
        });
        (api, t)
    }
    fn add(root: &Path, api: &Api) {
        let cfg = Settings {
            server: api.base.clone(),
            tags: vec![2, 3],
            kind: Some(4),
            who: Some(5),
            ..Default::default()
        };
        let pages = [Arc::new(image::RgbImage::new(60, 40))];
        enqueue(root, &cfg, &pages, 300, "Счёт", None).unwrap();
    }
    #[test]
    fn upload_poll_and_deduplicate() {
        for response in [
            r#"[{"task_id":"task-1","status":"SUCCESS","related_document":"42"}]"#,
            r#"{"results":[{"task_id":"task-1","status":"success","related_document_ids":[42]}]}"#,
        ] {
            let (api, t) = mock(vec![
                (
                    "POST /paperless/api/documents/post_document/",
                    r#""task-1""#,
                ),
                ("GET /paperless/api/tasks/?task_id=task-1", response),
            ]);
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            add(root, &api);
            add(root, &api);
            assert_eq!(read(root).unwrap().len(), 1);
            let a = process(root, &api).unwrap();
            assert_eq!(a[0].task.as_deref(), Some("task-1"));
            assert!(a[0].pdf(root).exists());
            let b = process(root, &api).unwrap();
            assert!(b[0].done);
            assert!(!b[0].pdf(root).exists());
            assert!(b[0].link().unwrap().ends_with("/documents/42/details"));
            add(root, &api);
            assert_eq!(read(root).unwrap().len(), 1);
            let data = t.join().unwrap();
            let body = String::from_utf8_lossy(&data[0]);
            assert_eq!(body.matches("name=\"tags\"").count(), 2);
            for field in [
                "%PDF-",
                "Счёт",
                "document_type",
                "correspondent",
                "application/pdf",
            ] {
                assert!(body.contains(field), "{field}")
            }
            assert!(
                !fs::read_to_string(queue(root))
                    .unwrap()
                    .contains("test-only")
            );
        }
    }
    #[test]
    fn uncertain_upload_needs_confirmation() {
        let (api, t) = mock(vec![("POST /paperless/api/documents/post_document/", "{}")]);
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        add(root, &api);
        let a = process(root, &api).unwrap();
        assert!(a[0].blocked && a[0].pdf(root).exists());
        t.join().unwrap();
        assert!(process(root, &api).unwrap()[0].blocked);
        retry(root, &a[0].hash).unwrap();
        assert!(!read(root).unwrap()[0].blocked);
    }
    #[test]
    fn list_pagination() {
        let (api, t) = mock(vec![
            (
                "GET /paperless/api/tags/?page_size=100&page=1",
                r#"{"results":[{"id":1,"name":"one"}],"next":"https://ignored.invalid/"}"#,
            ),
            (
                "GET /paperless/api/tags/?page_size=100&page=2",
                r#"{"results":[{"id":2,"name":"two"}],"next":null}"#,
            ),
        ]);
        assert_eq!(api.list("tags").unwrap().len(), 2);
        t.join().unwrap();
    }
    #[test]
    fn reject_insecure_urls() {
        for s in [
            "http://example.org",
            "https://user:pass@example.org",
            "file:///tmp/x",
            "https://example.org/?token=abc",
        ] {
            assert!(normalize(s).is_err())
        }
        assert_eq!(
            normalize("https://example.org/docs/").unwrap(),
            "https://example.org/docs"
        );
    }
    #[test]
    fn offline_keeps_pdf_and_isolates_servers() {
        let (mut api, t) = mock(vec![]);
        t.join().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        add(root, &api);
        let a = process(root, &api).unwrap();
        assert!(!a[0].blocked && a[0].pdf(root).exists() && a[0].task.is_none());
        api.base.push_str("/another");
        assert_eq!(process(root, &api).unwrap()[0].status, a[0].status);
    }
}
