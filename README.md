<div align="center">

# Folio

**Сканирование и обработка документов на Rust**  
**Document scanning and editing in Rust**

[Русский](#ru) · [English](#en) &nbsp; | &nbsp; [Ubuntu](#ubuntu-ru) · [Windows](#windows-ru) · [macOS](#macos-ru)

<img src="docs/folio.png" alt="Главное окно Folio с панелью страниц и инструментами редактирования / Folio main window with page thumbnails and editing tools" width="960">

</div>

<a id="ru"></a>

## Русский

<p align="center">
  <a href="https://github.com/AmbrellaNotEvil/FolioPDF/releases/latest/download/Folio-Windows.exe"><img src="docs/windows-ru.svg" alt="Скачать для Windows x64" width="228"></a>
  &nbsp;
  <a href="https://github.com/AmbrellaNotEvil/FolioPDF/releases/latest/download/Folio-Ubuntu"><img src="docs/ubuntu-ru.svg" alt="Скачать для Ubuntu x64" width="228"></a>
</p>

Folio помогает собрать бумажные листы и фотографии в один PDF. Отсканируйте страницы, выровняйте текст, уберите лишние поля и расставьте листы в нужном порядке. При сохранении Folio сам создаст папку с сегодняшней датой.

**Интерфейс приложения на русском языке.** Обработка происходит на компьютере. Для редактирования готовых изображений сканер не нужен.

<img width="1160" height="780" alt="Folio" src="https://github.com/user-attachments/assets/44651d9a-c55f-47f5-abcd-3aafff06dbe5" />

### Возможности

| Задача | Что умеет Folio |
| --- | --- |
| Получить страницы | Сканирование в цвете при 150, 300 или 600 dpi, открытие файлов и перетаскивание в окно |
| Исправить наклон | Автовыравнивание по строкам текста в пределах ±8°, поворот на 90° или вручную от −360° до +360° с предпросмотром |
| Подготовить изображение | Обрезка мышью, усиление контраста, оттенки серого и чёрно-белый режим |
| Собрать документ | Миниатюры, масштабирование, перестановка и удаление страниц, отмена до шести правок на каждой странице |
| Сохранить результат | Все страницы в один PDF или текущая страница в JPG, JPEG, PNG, TIFF, BMP или WebP |

### Установка

Для сборки скачайте исходники через **Code → Download ZIP**, распакуйте архив и откройте терминал в папке с `Cargo.toml`. Установите стабильную версию [Rust с Cargo](https://rustup.rs/). Если у вас уже есть готовый файл для Ubuntu или Windows, Rust не потребуется.

<a id="ubuntu-ru"></a>

#### Ubuntu

1. Установите средства сканирования. Для HP Ink Tank 319 нужны пакеты HP из второй команды.

   ```bash
   sudo apt install sane-utils
   sudo apt install hplip libsane-hpaio
   scanimage -L
   ```

2. Если у вас есть **Folio-Ubuntu**, откройте терминал в папке с файлом и выполните

   ```bash
   install -Dm755 Folio-Ubuntu "$HOME/.local/bin/folio"
   "$HOME/.local/bin/folio"
   ```

   Для сборки из исходников выполните в папке проекта

   ```bash
   sudo apt install build-essential pkg-config
   cargo build --release --locked
   install -Dm755 target/release/folio "$HOME/.local/bin/folio"
   "$HOME/.local/bin/folio"
   ```

<details>
<summary>HP подключён по USB, но сканер не найден</summary>

HP Ink Tank 319 может определяться как **Ink Tank 310 series**. Проверьте подключение командой `lsusb`. Если доступ к устройству предоставлен группе `scanner`, а команда `id -nG` её не показывает, выполните

```bash
sudo usermod -aG scanner "$USER"
```

Полностью выйдите из сеанса Ubuntu, войдите снова и повторите `scanimage -L`. Если сканеров несколько, задайте идентификатор нужного устройства из вывода этой команды в переменной окружения `FOLIO_DEVICE` перед запуском. По умолчанию Folio использует первый сканер SANE.

</details>

<a id="windows-ru"></a>

#### Windows x64

1. Установите драйвер сканера с поддержкой **WIA**. Проверьте, что Windows видит устройство. Для прямого сканирования Folio использует Windows PowerShell.
2. Если у вас есть **Folio-Windows.exe**, запустите его. Файл не подписан.
3. Для самостоятельной сборки установите Visual Studio Build Tools с компонентами разработки классических приложений на C++ и Windows SDK. В PowerShell выполните

   ```powershell
   cargo build --release --locked
   .\target\release\folio.exe
   ```

<a id="macos-ru"></a>

#### macOS

1. Установите инструменты разработчика командой `xcode-select --install`, если они ещё не установлены.
2. В папке проекта выполните

   ```bash
   bash build-mac.command
   open Folio.app
   ```

3. Перетащите созданное приложение **Folio.app** в папку «Программы». Скрипт собирает приложение для вашего Mac и подписывает его локально.

Для прямого сканирования нужен `scanimage` с совместимым драйвером SANE. Если драйвера нет, нажмите **«Захват изображений…»**, сохраните скан в системной программе и откройте файл в Folio.

### Первый документ

1. Откройте **«Настройки»** и выберите папку. По умолчанию используется папка `Folio` в домашнем каталоге.
2. Выберите **300 dpi** для обычного текста. Нажмите **«Сканировать»** для каждого листа или добавьте фотографии через **«Открыть…»**.
3. Выберите миниатюру и нажмите **«Выровнять по тексту» → «Применить поворот»**. Для обрезки выделите нужную область мышью и подтвердите выбор.
4. Проверьте порядок страниц, выберите **PDF** и нажмите **«Сохранить»**. Кнопка **«Открыть папку»** покажет результат.

При первом сохранении за день Folio создаёт папку в формате `ДД-ММ-ГГГГ`. Время и порядковый номер в имени защищают файлы от перезаписи.

```text
Folio/
├── 21-12-2026/
│   ├── Скан_09-30-00_01.pdf
│   └── Скан_09-30-00_02.pdf
└── 22-12-2026/
    └── Скан_14-20-10_01.png
```

> **Важно.** PDF содержит изображения без распознавания текста (OCR). Размер всех листов рассчитывается по разрешению, выбранному при экспорте. Для сохранения масштаба используйте одно значение dpi для всего документа. Из многостраничного TIFF открывается только первая страница.

[К началу](#folio) · [English ↓](#en)

---

<a id="en"></a>

## English

<p align="center">
  <a href="https://github.com/AmbrellaNotEvil/FolioPDF/releases/latest/download/Folio-Windows.exe"><img src="docs/windows-en.svg" alt="Download for Windows x64" width="228"></a>
  &nbsp;
  <a href="https://github.com/AmbrellaNotEvil/FolioPDF/releases/latest/download/Folio-Ubuntu"><img src="docs/ubuntu-en.svg" alt="Download for Ubuntu x64" width="228"></a>
</p>

Folio turns paper scans and photos into a single PDF. Straighten text, trim the margins and arrange the pages before saving. Folio creates a folder for the current date when you save your first file of the day.

**The app interface is in Russian.** Images are processed locally. You can edit existing files without a scanner.

### Features

| Task | What you can do |
| --- | --- |
| Capture pages | Scan in color at 150, 300 or 600 dpi, open files or drag images into the window |
| Straighten text | Detect skew up to ±8°, rotate in 90° steps or preview a custom angle from −360° to +360° |
| Clean up a scan | Crop with the mouse, increase contrast, convert to grayscale or black and white |
| Arrange a document | Browse thumbnails, zoom, reorder or remove pages and undo up to six edits per page |
| Export | Save all pages as one PDF or the current page as JPG, JPEG, PNG, TIFF, BMP or WebP |

### Installation

[Ubuntu](#ubuntu-en) · [Windows](#windows-en) · [macOS](#macos-en)

To build from source, select **Code → Download ZIP**, extract the archive and open a terminal in the folder containing `Cargo.toml`. Install stable [Rust and Cargo](https://rustup.rs/). Prebuilt Ubuntu and Windows binaries run without Rust.

<a id="ubuntu-en"></a>

#### Ubuntu

1. Install the scanning tools. The second command adds HP support for the Ink Tank 319.

   ```bash
   sudo apt install sane-utils
   sudo apt install hplip libsane-hpaio
   scanimage -L
   ```

2. If you have **Folio-Ubuntu**, run these commands from the folder containing the binary.

   ```bash
   install -Dm755 Folio-Ubuntu "$HOME/.local/bin/folio"
   "$HOME/.local/bin/folio"
   ```

   To build from source, run these commands from the project folder instead.

   ```bash
   sudo apt install build-essential pkg-config
   cargo build --release --locked
   install -Dm755 target/release/folio "$HOME/.local/bin/folio"
   "$HOME/.local/bin/folio"
   ```

<details>
<summary>HP is connected over USB but the scanner is missing</summary>

The HP Ink Tank 319 may appear as **Ink Tank 310 series**. Check the USB connection with `lsusb`. If the device grants access to the `scanner` group and `id -nG` does not list it, run

```bash
sudo usermod -aG scanner "$USER"
```

Log out of Ubuntu completely, sign back in and run `scanimage -L` again. To select a specific scanner, set the `FOLIO_DEVICE` environment variable to its device ID from that command before starting Folio. By default, Folio uses the first SANE scanner.

</details>

<a id="windows-en"></a>

#### Windows x64

1. Install a **WIA** scanner driver and check that Windows detects the device. Folio uses Windows PowerShell for direct scanning.
2. If you have **Folio-Windows.exe**, run it directly. The executable is unsigned.
3. To build from source, install Visual Studio Build Tools with the Desktop development with C++ workload and the Windows SDK. Run the following in PowerShell.

   ```powershell
   cargo build --release --locked
   .\target\release\folio.exe
   ```

<a id="macos-en"></a>

#### macOS

1. If needed, install the Xcode Command Line Tools with `xcode-select --install`.
2. Run the following from the project folder.

   ```bash
   bash build-mac.command
   open Folio.app
   ```

3. Drag **Folio.app** into Applications. The script builds for your Mac’s architecture and signs the app locally.

Direct scanning requires `scanimage` and a compatible SANE driver. If unavailable, click **Захват изображений…** (Image Capture), save the scan in the system app and open it in Folio.

### Your first document

1. Open **Настройки** (Settings) and choose a destination. The default is the `Folio` folder in your home directory.
2. Choose **300 dpi** for printed text. Click **Сканировать** (Scan) for each sheet or **Открыть…** (Open) to import photos.
3. Select a thumbnail and click **Выровнять по тексту** (Straighten text), then **Применить поворот** (Apply rotation). To crop, click **Обрезка**, drag over the area you want to keep and confirm.
4. Check the page order, select **PDF** and click **Сохранить** (Save). Click **Открыть папку** (Open folder) to find the result.

The first save each day creates a `DD-MM-YYYY` folder. Filenames include the time and a counter to avoid overwriting previous scans, for example `Folio/22-12-2026/Скан_14-20-10_01.pdf`.

> **Export notes.** PDFs contain images without OCR. Folio uses the export dpi setting to calculate the physical size of every page. Use the same resolution throughout a document to preserve scale. Only the first page of a multipage TIFF is imported.

[Back to top](#folio) · [Русский ↑](#ru)


