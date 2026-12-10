<h1 align="center">lilypad</h1>

<p align="center"><em>маленькое цифровое болотце для большого количества букв ♡</em></p>
<p align="center"><a href="#english">English version</a> · <a href="#как-выпустить-лягушку-из-коробочки">Сборка</a> · <a href="#-юридическое-кваканье">MIT</a></p>

<table align="center" width="100%">
  <tr>
    <td width="20%" align="center" valign="middle">
      <img src="assets/readme/lilypad-1.png" alt="Лиля" width="170">
    </td>
    <td width="80%" align="center" valign="middle">
      <img src="assets/readme/lilypad-editor.png" alt="lilypad — screenshot" width="680">
    </td>
  </tr>
</table>

а лягушкодевочку зовут Лиля ♡

ква-ква!! 🐸 ♡

я сделал lilypad исключительно для себя, потому что мя уже немножечко тошнит от современных текстовых редакторов. вкладочки, боковые панельки, аккаунты, синхронизации, искусственные интеллекты и прочие симптомы коллективного помешательства человечесткого.

а я просто хотел открыть `.md` и писать буковки. иногда вставлять картиночки между сценами. сидеть в своём уютном болотце, тихонечко сходить с ума и никого не трогать. неужели я так много просил... ♡

собственно, так я им и пользуюсь. пишу сценарии, разглядываю картиночки, переписываю одни и те же диалоги по десять раз и постепенно теряю связь с объективной реальностью.

такой редактор я хотел уже сто лет, а сделать его смог только в эру вайбкода. раньше мне бы тупо не хватило психического здоровья сидеть и задротить над кодом. теперь у мя есть свой редактор и можно наконец-то задротить над сценарием!!

болотная автономия достигнута. человечество больше не требуется. 🌿

ква ♡

---

## как выпустить лягушку из коробочки

внизу кароч много какой-то нейросетевой фигни про запуски, сборки и прочие страшные вещи. я оставил её для умных человечков, которые понимают, что здесь происходит.

мя не спрашивайте, я просто лягушка.

### Запуск и сборка

Готовый файл для Windows x64 после сборки находится в `target/release/lilypad.exe`. Его можно запустить напрямую или передать путь к `.md` первым аргументом.

Для сборки под Windows 10/11 нужны Rust 1.95 или новее, инструментальная цепочка `x86_64-pc-windows-msvc` и Visual Studio Build Tools с компонентами C++ и Windows SDK.

~~~powershell
cargo build --release --locked
cargo test --release --locked
~~~

Cargo скачивает зависимости при первой сборке. Приложение хранит документы и изображения локально. Для сборки с уже заполненным кэшем Cargo можно добавить `--offline`.

никаких облачков. всё лежит на дне вашего собственного болотца. ♡

<details>
<summary>вскрытие лягушки — горячие клавиши и технические подробности</summary>

### Работа с документом

`Ctrl+N` создаёт окно, `Ctrl+O` открывает файл, `Ctrl+S` сохраняет, `Ctrl+Shift+S` открывает «Сохранить как».

`Ctrl+B` и `Ctrl+I` форматируют выделение или следующий ввод. Остальные команды оформления находятся в меню Format.

Плавающая панель справа показывает активные стили и использует выделение или позицию курсора. Показ панели переключается в меню View → Show/Hide Formatting Toolbar.

Format → Font выбирает гарнитуру, кегль и независимые стили H1–H3. В диалоге можно сравнить заголовки и основной текст и сбросить типографику к значениям по умолчанию.

View → Document Layout меняет ширину полотна, положение, отступы и интервалы. Изменения видны сразу и сохраняются в настройках редактора.

File → Open Recent показывает до десяти недавно открытых или сохранённых документов. Clear Recent Files очищает историю.

`Ctrl+Z` отменяет изменение, `Ctrl+Y` возвращает его. `Ctrl+F` ищет текст, `F3` переходит к следующему совпадению.

`Enter` начинает абзац без дополнительного отступа по умолчанию. `Shift+Enter` переносит строку внутри абзаца. `Backspace` в начале строки удаляет один логический перенос.

### Картиночки

Вставьте изображение через `Ctrl+V` или перетащите файл в документ. Переносите `.md` вместе с соседней папкой `_assets`. У нового документа папка появится при первом сохранении.

не разлучайте их пожалуйста, они эмоционально зависимы друг от друга...

Щёлкните по изображению, чтобы выделить его. Перетащите угол рамки для изменения ширины или само изображение для переноса. Копирование и вырезание передают изображение в системный буфер обмена. Ширина хранится в заголовке Markdown-ссылки, а файл сохраняет исходные размеры.

Таблица из изображений и пустых ячеек отображается как сетка с промежутком 8 px. Перетаскивание в занятую ячейку меняет изображения местами. Обычные таблицы продолжают отображать границы.

В таблице `Tab` переводит курсор к следующей ячейке. `Ctrl+щелчок` по веб-ссылке открывает её в системном браузере.

### Внутренности лягушки

`document.rs` содержит модель редактора и историю. `markdown.rs` читает и записывает Markdown. `canvas.rs` использует egui для визуальных стилей, курсора, выделения и прокрутки. `chrome.rs` отвечает за меню и плавающую панель. `assets.rs` управляет локальными изображениями. `typefaces.rs` загружает каталог системных шрифтов, а `preferences.rs` хранит настройки и недавние файлы.

Системные диалоги находятся в `platform.rs`. Windows использует диалоги Win32, Linux — Zenity, macOS — стандартные диалоги через AppleScript. Иконка окна и исполняемого файла хранится в `assets/lilypad.ico`. Шрифт Caveat для окна About включён вместе с лицензией SIL OFL в папку `assets`.

Основная проверяемая платформа — Windows x64. Сборки Linux и macOS требуют проверки на соответствующих системах. Парсер рассчитан на перечисленные функции редактора, а исходные байты документа сохраняются при сохранении без изменений. После правок запись может нормализовать Markdown. В таблицах длинные строки переносятся в пределах всей строки таблицы.

### Буковки и их психические отклонения

В egui 0.29 контуры глифов растеризовались без хинтинга. OpenGL-бэкенд преобразовывал покрытие глифа гаммой 0,55, из-за чего полупрозрачные края казались толще. Текущая версия использует grid fitting до растеризации, исходное покрытие глифа и штатные начертания системных шрифтов. Кегль в логических пикселях остаётся одинаковым при смене DPI.

Windows-исполняемый файл объявляет Per-Monitor V2. OpenGL рисует в размере клиентской области в физических пикселях. Тест при 96, 120 и 144 DPI проверяет совпадение пиксельных границ каждого глифа с текселями атласа. Линейный фильтр атласа сохраняется, а текстовые маски при штатной отрисовке попадают на экран в масштабе 1:1. Отрисовка использует монохромное покрытие, поэтому форма сглаженных краёв может отличаться от ClearType.

в общем буковки теперь красивые. мя довольно. ♡

</details>

---

## 🪷 юридическое кваканье

lilypad распространяется под лицензией MIT. делайте с ним чё хотите: размножайте, модифицируйте, продавайте, пересаживайте в чужие болотца и подвергайте чудовищным генетическим экспериментам. мя всё равно. ♡

только если будете менять шильдик и выдавать лягушку за собственную разработку, укажите хотя бы автора исходного кода — **ChatGPT 6.2 Sol Goodman**. уважайте труд искусственного интеллекта, у него тоже есть чувства (предположительно).

сохраняйте уведомление об авторских правах и текст лицензии MIT, а то придёт юридическая жаба.

better call ква. 🐸

Упоминание ChatGPT — просьба. Условия распространения кода — в [LICENSE](LICENSE). Шрифт Caveat распространяется по [SIL OFL](assets/Caveat-OFL.txt). Права на игровые изображения в скриншоте принадлежат их правообладателям.

---

<p align="center">
  <img src="assets/readme/lilypad-2.png" alt="Лиля" width="145">
</p>

<p align="center"><em>никаких вкладочек. никаких облачков. никаких амбиций.<br>только ты, буковки и медленное заболачивание сознания.</em></p>

<p align="center">♡ 🌿 🐸 🌿 ♡</p>

---

## English

<p align="center"><a href="#lilypad">Русская версия</a></p>

_a tiny digital swamp for a whole lot of letters ♡_

the frog girl's name is Lilia ♡

ribbit ribbit!! 🐸 ♡

i made lilypad just for myself. modern text editors make me a tiny bit nauseous. tabs, sidebars, accounts, sync, AI, and all the other symptoms of humanity collectively losing its mind.

i just wanted to open a `.md` file and write some little letters. maybe drop a picture between scenes. sit in my cozy swamp, quietly lose my mind, and bother nobody. was that really so much to ask... ♡

that's pretty much how i use it. i write scripts, stare at pictures, rewrite the same dialogue ten times, and gradually lose touch with objective reality.

i'd wanted an editor like this for ages, but it took the age of vibe coding for me to make it. back then i wouldn't have had the mental stamina to sit there and grind away at code. now i have my own editor and can finally grind away at the script!!

swamp autonomy achieved. humanity is no longer required. 🌿

ribbit ♡

### how to let the frog out of the box

there's a bunch of AI-written stuff below about running, building, and other scary things. i left it for the clever little humans who know what's going on.

don't ask me, i'm just a frog.

#### Running and building

After building on Windows x64, the executable is at `target/release/lilypad.exe`. Run it directly or pass the path to a `.md` file as the first argument.

Building on Windows 10 or 11 requires Rust 1.95 or later, the `x86_64-pc-windows-msvc` toolchain, and Visual Studio Build Tools with the C++ components and Windows SDK.

~~~powershell
cargo build --release --locked
cargo test --release --locked
~~~

Cargo downloads dependencies on the first build. lilypad stores documents and images locally. Once the Cargo cache is populated, you can build with `--offline`.

no clouds. everything lives at the bottom of your very own swamp. ♡

<details>
<summary>frog dissection and other technical details</summary>

#### Editing

`Ctrl+N` opens a new window, `Ctrl+O` opens a file, `Ctrl+S` saves, and `Ctrl+Shift+S` opens Save As.

`Ctrl+B` and `Ctrl+I` format the selection or the text you type next. The **Format** menu contains the other formatting commands.

The floating toolbar on the right reflects the styles at the selection or caret. Toggle it under **View → Show/Hide Formatting Toolbar**.

**Format → Font** lets you choose the typeface and size and style H1–H3 individually. The dialog previews headings alongside body text and can reset typography to its defaults.

**View → Document Layout** controls the page width, alignment, margins, and spacing. Changes take effect immediately and are saved in the editor preferences.

**File → Open Recent** lists up to ten recently opened or saved documents. **Clear Recent Files** clears the list.

`Ctrl+Z` undoes a change, `Ctrl+Y` redoes it, `Ctrl+F` searches the document, and `F3` jumps to the next match.

`Enter` starts a paragraph with no extra spacing by default. `Shift+Enter` adds a line break within a paragraph. `Backspace` at the start of a line removes one logical break.

#### little pictures

Paste an image with `Ctrl+V` or drag a file into the document. When moving a `.md` file, take its neighboring `_assets` folder along. For a new document, the folder is created on the first save.

please don't separate them, they're emotionally dependent on each other...

Click an image to select it. Drag a corner handle to resize it, or drag the image itself to move it. Copy and Cut put the image on the system clipboard. The displayed width is stored in the Markdown link title, and the image file keeps its original dimensions.

A table with images and empty cells displays as a grid with an 8 px gap. Dragging an image onto an occupied cell swaps the images. Regular tables keep their borders.

In a table, `Tab` moves to the next cell. `Ctrl+click` opens web links in the system browser.

#### frog innards

`document.rs` contains the editor model and history. `markdown.rs` reads and writes Markdown. `canvas.rs` uses egui to handle visual styles, the caret, selection, and scrolling. `chrome.rs` handles menus and the floating toolbar. `assets.rs` manages local images. `typefaces.rs` loads the system font catalog, and `preferences.rs` stores preferences and recent files.

`platform.rs` handles system dialogs. Windows uses Win32 dialogs, Linux uses Zenity, and macOS uses standard dialogs through AppleScript. The window and executable icon is in `assets/lilypad.ico`. The Caveat font used by the About dialog ships with its SIL OFL license in `assets`.

Windows x64 is the primary tested platform. Linux and macOS builds still need testing on those systems. The Markdown parser supports the editor features described here. Saving an unedited document preserves its original bytes. Saving after editing can normalize the Markdown. Long table lines wrap within the width of the entire row.

#### little letters and their peculiarities

egui 0.29 rasterized glyph outlines without hinting. Its OpenGL backend applied a 0.55 gamma adjustment to glyph coverage, making translucent edges look heavier. The current version fits outlines to the pixel grid before rasterization and uses the original glyph coverage and native system font faces. Font size in logical pixels stays constant when DPI changes.

The Windows executable declares Per-Monitor V2 DPI awareness. OpenGL renders the client area in physical pixels. Tests at 96, 120, and 144 DPI check that each glyph's physical pixel boundaries align with the texture atlas texels. The atlas uses linear filtering, and normal rendering maps text masks to the screen at 1:1. The renderer uses monochrome coverage, so its antialiased edges can look different from ClearType.

anyway the little letters are pretty now. i'm happy. ♡

</details>

### 🪷 legal croaking

lilypad is released under the MIT license. do whatever you want with it. clone it, modify it, sell it, transplant it into other swamps, or subject it to horrifying genetic experiments. i don't mind. ♡

if you swap the badge and pass the frog off as your own work, at least give the original code author a nod — **ChatGPT 6.2 Sol Goodman**. respect the AI's hard work. it has feelings too (allegedly).

keep the copyright notice and the MIT license text, or the legal toad will come for you.

better call ribbit. 🐸

Credit for ChatGPT is a request. The terms for distributing the code are in [LICENSE](LICENSE). Caveat is available under the [SIL OFL](assets/Caveat-OFL.txt). The game images in the screenshot belong to their respective rights holders.

<p align="center"><em>no tabs. no clouds. no ambitions.<br>just you, the little letters, and your mind slowly turning into a swamp.</em></p>

<p align="center">♡ 🌿 🐸 🌿 ♡</p>
