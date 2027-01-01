use crate::updates::{self, Download, Update};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
static RESTARTED: AtomicBool = AtomicBool::new(false);
use crate::game_icon;
use cursorlite::*;
use std::{
    ptr::{null, null_mut},
    time::Duration,
};
use windows_reactor::*;
use windows_sys::{
    Win32::{Foundation::*, System::Threading::CreateMutexW, UI::WindowsAndMessaging::*},
    core::w,
};
pub(super) fn call(msg: u32) -> usize {
    unsafe {
        let h = engine();
        if h.is_null() {
            return 0;
        }
        let mut reply = 0;
        SendMessageTimeoutW(h, msg, 0, 0, SMTO_ABORTIFHUNG, 1500, &mut reply);
        reply
    }
}
#[derive(Clone)]
enum Msg {
    Language(Language),
    Page(usize),
    Select(Option<usize>),
    Browse,
    Add,
    Remove,
    Import,
    Refresh,
    Process(Option<usize>),
    Area(Option<usize>),
    Field(usize, Option<f64>),
    Background(bool),
    Pause,
    Start(bool),
    Theme(Option<usize>),
    Log(Option<usize>),
    Key(String),
    CommitKey,
    Quit,
    Poll,
    Auto(bool),
    Check,
    Notes,
    Install,
    Checked(Result<Option<Update>, updates::Error>),
    Downloaded(Result<Arc<Download>, updates::Error>),
}
struct Panel {
    task: Option<ComponentTask>,
    available: Option<Update>,
    checked: bool,
    problem: Option<updates::Error>,
    game_icon: Option<EncodedImage>,
    cfg: Config,
    selected: usize,
    apps: Vec<String>,
    pick: Option<usize>,
    page: usize,
    status: usize,
    note: String,
    key: String,
    boot: bool,

    _timer: ComponentTimer,
    pending: Option<ComponentTimer>,
}
fn hotkey(key: u16) -> String {
    if key == 0 {
        return String::new();
    }
    let mut parts = Vec::new();
    for (flag, label) in [(512, "Ctrl"), (1024, "Alt"), (256, "Shift"), (32768, "Win")] {
        if key & flag != 0 {
            parts.push(label.to_string())
        }
    }
    let vk = key as u8;
    parts.push(match vk {
        112..=135 => format!("F{}", vk - 111),
        48..=57 | 65..=90 => (vk as char).to_string(),
        _ => format!("VK{vk}"),
    });
    parts.join("+")
}
fn parse(s: &str) -> Option<u16> {
    if s.trim().is_empty() {
        return Some(0);
    }
    let mut key = 0;
    for v in s.to_uppercase().split('+').map(str::trim) {
        key |= match v {
            "CTRL" => 512,
            "SHIFT" => 256,
            "ALT" => 1024,
            "WIN" => 32768,
            _ => {
                if key & 255 != 0 {
                    return None;
                }
                if v.len() == 1 && v.as_bytes()[0].is_ascii_alphanumeric() {
                    v.as_bytes()[0] as u16
                } else if let Some(n) = v.strip_prefix('F') {
                    111 + n.parse::<u16>().ok().filter(|n| (1..=24).contains(n))?
                } else {
                    v.strip_prefix("VK")?.parse::<u8>().ok()? as u16
                }
            }
        }
    }
    (key & 255 != 0).then_some(key)
}
impl Drop for Panel {
    fn drop(&mut self) {
        if self.pending.is_some()
            && let Some(key) = parse(&self.key)
            && key != self.cfg.key
            && !engine().is_null()
        {
            self.cfg.key = key;
            if let Err(e) = self.apply() {
                unsafe {
                    MessageBoxW(
                        null_mut(),
                        wide(&e).as_ptr(),
                        w!("CursorLite"),
                        MB_ICONERROR,
                    );
                }
            }
        }
    }
}
impl Panel {
    fn in_foreground(&self) -> bool {
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
        }
        pid == std::process::id()
    }
    fn check(&mut self, c: &ComponentContext<Self>) {
        if self.task.is_none() {
            self.available = None;
            self.problem = None;
            self.task = Some(c.spawn_background(|_| Msg::Checked(updates::check())));
        }
    }
    fn update_card(&self, c: &ViewContext<Self>) -> Border {
        let tr = |it, en| self.cfg.language.text(it, en);
        let busy = self.task.is_some();
        let status = if let Some(e) = self.problem {
            e.message(self.cfg.language).to_string()
        } else if busy {
            if self.available.is_some() {
                tr("Download e verifica…", "Downloading and verifying…")
            } else {
                tr("Controllo in corso…", "Checking for updates…")
            }
            .into()
        } else if let Some(u) = &self.available {
            format!("{} {}", tr("Disponibile", "Available"), u.version)
        } else if self.checked {
            tr("CursorLite è aggiornato.", "CursorLite is up to date.").into()
        } else {
            tr(
                "Cerca nuove versioni su GitHub.",
                "Check GitHub for new releases.",
            )
            .into()
        };
        let action: View = if self.available.is_some() {
            row()
                .spacing(8.)
                .children((
                    btn(c, Symbol::Document, tr("Novità", "What's new"), Msg::Notes),
                    btn(
                        c,
                        Symbol::Import,
                        tr("Scarica e installa", "Download and install"),
                        Msg::Install,
                    )
                    .is_enabled(!busy),
                ))
                .into()
        } else {
            btn(
                c,
                Symbol::Refresh,
                tr("Controlla aggiornamenti", "Check for updates"),
                Msg::Check,
            )
            .is_enabled(!busy)
            .into()
        };
        let auto = tr("Controllo automatico", "Automatic checks");
        card(
            StackPanel::new().spacing(14.).children((
                option(&format!("CursorLite {}", updates::VERSION), &status, action),
                option(
                    auto,
                    tr(
                        "Una volta al giorno quando apri le impostazioni.",
                        "Once a day when you open Settings.",
                    ),
                    ToggleSwitch::new()
                        .automation_name(auto)
                        .on_content(tr("Attivato", "On"))
                        .off_content(tr("Disattivato", "Off"))
                        .is_on(self.cfg.auto_updates)
                        .on_toggled(c.callback(Msg::Auto)),
                ),
            )),
        )
    }
    fn profile_icon(&self) -> Border {
        let visual: View = match &self.game_icon {
            Some(data) => Image::new()
                .source_data(data.clone())
                .width(44.)
                .height(44.)
                .into(),
            None => TextBlock::new()
                .text("\u{e7fc}")
                .font_family("Segoe Fluent Icons")
                .font_size(29.)
                .foreground(Color::rgb(126, 207, 255))
                .text_alignment(TextAlignment::Center)
                .vertical_alignment(VerticalAlignment::Center)
                .into(),
        };
        Border::new()
            .width(58.)
            .height(58.)
            .corner_radius(10.)
            .background(Color::rgb(32, 39, 50))
            .content(visual)
    }

    fn add(&mut self, path: String) {
        self.selected = self
            .cfg
            .profiles
            .iter()
            .position(|p| p.matches(&path))
            .unwrap_or_else(|| {
                self.cfg.profiles.push(Profile {
                    path,
                    ..Default::default()
                });
                self.cfg.profiles.len() - 1
            });
        self.page = 0;
        self.note = "".into();
    }
    fn apply(&mut self) -> Result<(), String> {
        let old = load()?;

        if self.status == 0 {
            return Err(self
                .cfg
                .language
                .text("Motore non disponibile.", "Engine unavailable.")
                .into());
        }
        save(&self.cfg).map_err(|e| e.to_string())?;
        let state = call(UPDATE);
        if state == 0 {
            save(&old).map_err(|e| e.to_string())?;
            call(UPDATE);
            return Err(self
                .cfg
                .language
                .text(
                    "Modifiche annullate. Verifica la scorciatoia e il motore.",
                    "Changes reverted. Check the shortcut and the engine.",
                )
                .into());
        }
        self.status = state;
        Ok(())
    }
}
fn row() -> StackPanel {
    StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(10.)
}
fn title(s: &str) -> TextBlock {
    TextBlock::new()
        .text(s)
        .font_size(28.)
        .font_weight(FontWeight::SEMI_BOLD)
}
fn label(s: &str) -> TextBlock {
    TextBlock::new()
        .text(s)
        .font_size(15.)
        .font_weight(FontWeight::SEMI_BOLD)
}
fn hint(s: &str) -> TextBlock {
    TextBlock::new()
        .text(s)
        .opacity(0.75)
        .font_size(13.)
        .text_wrapping(TextWrapping::Wrap)
}
fn option(title: &str, description: &str, control: impl Into<View>) -> Grid {
    Grid::new()
        .columns([GridLength::STAR, GridLength::Auto])
        .children((
            StackPanel::new()
                .spacing(3.)
                .children((label(title), hint(description))),
            Border::new()
                .grid_column(1)
                .vertical_alignment(VerticalAlignment::Center)
                .content(control),
        ))
}
fn card(content: impl Into<View>) -> Border {
    Border::new()
        .background(ThemeBrush::CardBackground)
        .border_brush(ThemeBrush::CardStroke)
        .border_thickness(1.)
        .padding(20.)
        .corner_radius(10.)
        .content(content)
}
fn btn(c: &ViewContext<Panel>, sym: Symbol, s: &str, msg: Msg) -> Button {
    Button::new()
        .automation_name(s)
        .content(row().children((SymbolIcon::new().symbol(sym), s.to_string())))
        .on_click(c.message(msg))
}
impl Component for Panel {
    type Input = ();
    type Message = Msg;
    fn create(_: &(), c: &ComponentContext<Self>) -> Self {
        let cfg = load().unwrap_or_default();
        let key = hotkey(cfg.key);
        Self {
            task: None,
            available: None,
            checked: false,
            problem: None,
            game_icon: cfg.profiles.first().and_then(|p| game_icon::load(&p.path)),
            cfg,
            selected: 0,
            page: 0,
            pick: None,
            apps: Vec::new(),
            status: call(STATUS),
            note: String::new(),
            key,
            boot: startup(),

            pending: None,
            _timer: c.set_timeout(Duration::from_secs(2), Msg::Poll),
        }
    }
    fn update(&mut self, msg: Msg, c: &ComponentContext<Self>) {
        let was_selected = self.selected;
        let before_empty = self.cfg.profiles.is_empty();
        let keep_note = matches!(msg, Msg::Import | Msg::Remove);
        let before = if matches!(
            msg,
            Msg::Poll
                | Msg::Key(_)
                | Msg::Process(_)
                | Msg::Select(_)
                | Msg::Page(_)
                | Msg::Refresh
                | Msg::Pause
                | Msg::Quit
        ) {
            None
        } else {
            Some(self.cfg.clone())
        };
        match msg {
            Msg::Auto(value) => self.cfg.auto_updates = value,
            Msg::Check => self.check(c),
            Msg::Checked(result) => {
                self.task = None;
                self.checked = result.is_ok();
                match result {
                    Ok(u) => self.available = u,
                    Err(e) => self.problem = Some(e),
                }
            }
            Msg::Notes => {
                if let Some(u) = &self.available {
                    u.notes()
                }
            }
            Msg::Install => {
                if self.task.is_none()
                    && let Some(u) = self.available.clone()
                {
                    self.problem = None;
                    self.task = Some(c.spawn_background(move |_| Msg::Downloaded(u.download())));
                }
            }
            Msg::Downloaded(result) => {
                self.task = None;
                let result = result.and_then(|data| {
                    if !self.in_foreground() {
                        return Err(updates::Error::Busy);
                    }
                    updates::install(&data)
                });
                match result {
                    Ok(()) => {
                        RESTARTED.store(true, Ordering::Relaxed);
                        let _ = c.close_window();
                    }
                    Err(e) => {
                        self.problem = Some(e);
                        self.available = None;
                    }
                }
            }
            Msg::Poll => {
                self.status = call(STATUS);
                if engine().is_null() {
                    let _ = c.close_window();
                }
                self._timer = c.set_timeout(Duration::from_secs(2), Msg::Poll)
            }
            Msg::Language(lang) => {
                self.cfg.language = lang;
                self.note.clear();
            }
            Msg::Page(i) => {
                self.page = i;
                if i == 2 && self.cfg.auto_updates && self.in_foreground() && updates::due() {
                    self.check(c);
                }
                if i == 1 {
                    self.apps = processes();
                    self.pick = None
                }
            }
            Msg::Select(Some(i)) if i < self.cfg.profiles.len() => self.selected = i,
            Msg::Browse => {
                if let Some(path) =
                    unsafe { choose(GetForegroundWindow(), false, self.cfg.language) }
                {
                    self.add(path)
                }
            }
            Msg::Add => {
                if let Some(p) = self.pick.and_then(|i| self.apps.get(i)) {
                    self.add(p.clone())
                } else {
                    self.note = self
                        .cfg
                        .language
                        .text(
                            "Seleziona un programma aperto.",
                            "Select a running program.",
                        )
                        .into()
                }
            }
            Msg::Refresh => {
                self.apps = processes();
                self.pick = None
            }
            Msg::Process(v) => self.pick = v,
            Msg::Remove => {
                if self.selected < self.cfg.profiles.len() {
                    self.cfg.profiles.remove(self.selected);
                    self.selected = self.selected.saturating_sub(1);
                    self.note = self
                        .cfg
                        .language
                        .text("Profilo rimosso.", "Profile removed.")
                        .into()
                }
            }
            Msg::Import => {
                let Some(path) =
                    (unsafe { choose(GetForegroundWindow(), true, self.cfg.language) })
                else {
                    return;
                };
                let Ok(text) = std::fs::read_to_string(path) else {
                    self.note = self
                        .cfg
                        .language
                        .text("Impossibile leggere il file.", "Could not read the file.")
                        .into();
                    return;
                };
                let Some(items) =
                    serde_json::from_str::<Config>(text.trim_start_matches('\u{feff}'))
                        .ok()
                        .map(|cfg| cfg.profiles)
                        .or_else(|| imported(&text))
                else {
                    self.note = self
                        .cfg
                        .language
                        .text("File di profili non valido.", "Invalid profile file.")
                        .into();
                    return;
                };
                let n = self.cfg.profiles.len();
                for p in items {
                    if !self.cfg.profiles.iter().any(|q| q.matches(&p.path)) {
                        self.cfg.profiles.push(p)
                    }
                }
                self.note = if n == self.cfg.profiles.len() {
                    self.cfg
                        .language
                        .text(
                            "Nessun nuovo profilo disponibile.",
                            "No new profiles found.",
                        )
                        .into()
                } else {
                    self.selected = n;
                    self.page = 0;
                    format!(
                        "{} {}.",
                        self.cfg
                            .language
                            .text("Profili importati:", "Imported profiles:"),
                        self.cfg.profiles.len() - n
                    )
                }
            }
            Msg::Area(Some(v)) => {
                if let Some(p) = self.cfg.profiles.get_mut(self.selected) {
                    p.monitor = v == 1
                }
            }
            Msg::Field(i, Some(v)) => {
                if let Some(p) = self.cfg.profiles.get_mut(self.selected) {
                    if i < 4 {
                        p.margin[i] = v as i32
                    } else {
                        p.interval = v as u32
                    }
                }
            }
            Msg::Key(s) => {
                self.key = s;
                self.pending = Some(c.set_timeout(Duration::from_millis(450), Msg::CommitKey));
            }
            Msg::CommitKey => {
                self.pending = None;
                let Some(key) = parse(&self.key) else {
                    self.note = self
                        .cfg
                        .language
                        .text(
                            "Scorciatoia non valida. Resta attiva quella precedente.",
                            "Invalid shortcut. The previous shortcut is still active.",
                        )
                        .into();
                    return;
                };
                self.cfg.key = key;
                self.note.clear();
            }
            Msg::Background(on) => self.cfg.exit_on_close = !on,
            Msg::Log(Some(i)) => self.cfg.log = i,
            Msg::Theme(Some(i)) => self.cfg.theme = i,
            Msg::Start(s) => {
                if s != self.boot {
                    self.note.clear();
                    if set_startup(s) {
                        self.boot = s;
                    } else {
                        self.note = self
                            .cfg
                            .language
                            .text(
                                "Avvio automatico non aggiornato.",
                                "Could not update startup settings.",
                            )
                            .into()
                    }
                }
            }
            Msg::Pause => {
                call(PAUSE);
                self.status = call(STATUS)
            }

            Msg::Quit => {
                unsafe {
                    PostMessageW(engine(), WM_CLOSE, 0, 0);
                }
                let _ = c.close_window();
            }
            _ => {}
        }
        if let Some(old) = before
            && old != self.cfg
        {
            if !keep_note {
                self.note.clear();
            }
            if let Err(e) = self.apply() {
                self.cfg = old;
                self.selected = self.selected.min(self.cfg.profiles.len().saturating_sub(1));
                self.key = hotkey(self.cfg.key);
                self.note = e;
            }
        }
        if was_selected != self.selected
            || keep_note
            || (self.game_icon.is_none() && self.cfg.profiles.len() == 1 && before_empty)
        {
            self.game_icon = self
                .cfg
                .profiles
                .get(self.selected)
                .and_then(|p| game_icon::load(&p.path));
        }
    }
    fn view(&self, _: &(), c: &mut ViewContext<Self>) -> View {
        let language = self.cfg.language;
        let tr = |it, en| language.text(it, en);
        let visuals = WindowVisuals::new()
            .client_size(904., 626.)
            .constraints(WindowConstraints {
                min_width: Some(892.),
                min_height: Some(480.),
                ..Default::default()
            })
            .theme(match self.cfg.theme {
                1 => WindowTheme::Light,
                2 => WindowTheme::Dark,
                _ => WindowTheme::System,
            })
            .backdrop(SystemBackdrop::Mica);
        c.window_visuals(visuals);
        let nav = |i, sym, s| {
            let selected = self.page == i;
            Grid::new().children((
                Border::new()
                    .corner_radius(6.)
                    .background(ThemeBrush::CardBackground)
                    .opacity(if selected { 1. } else { 0. }),
                btn(c, sym, s, Msg::Page(i))
                    .height(42.)
                    .width(194.)
                    .padding(Thickness::new(16., 0., 0., 0.))
                    .horizontal_content_alignment(HorizontalAlignment::Left)
                    .style(ButtonStyle::Subtle),
                Border::new()
                    .width(3.)
                    .height(18.)
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .corner_radius(2.)
                    .background(ThemeBrush::Accent)
                    .opacity(if selected { 1. } else { 0. }),
            ))
        };
        let language_button = |lang, code: &'static str, name: &'static str| {
            Button::new()
                .content(code)
                .automation_name(name)
                .width(46.)
                .height(30.)
                .style(if language == lang {
                    ButtonStyle::Accent
                } else {
                    ButtonStyle::Subtle
                })
                .on_click(c.message(Msg::Language(lang)))
        };
        let switcher = Border::new()
            .background(ThemeBrush::CardBackground)
            .border_brush(ThemeBrush::CardStroke)
            .border_thickness(1.)
            .corner_radius(7.)
            .padding(3.)
            .grid_column(1)
            .vertical_alignment(VerticalAlignment::Center)
            .content(row().spacing(2.).children((
                language_button(Language::En, "EN", "English"),
                language_button(Language::It, "IT", "Italiano"),
            )));
        let rail = Grid::new()
            .rows([GridLength::STAR, GridLength::Auto])
            .children((
                StackPanel::new().spacing(5.).children((
                    row().margin(Thickness::new(8., 4., 0., 27.)).children((
                        Image::new()
                            .source_data(EncodedImage::from_static(include_bytes!(
                                "../assets/mark.png"
                            )))
                            .width(43.)
                            .height(43.),
                        StackPanel::new().children((
                            TextBlock::new()
                                .text("CursorLite")
                                .font_size(19.)
                                .font_weight(FontWeight::SEMI_BOLD),
                            row().spacing(6.).children((
                                Border::new()
                                    .width(8.)
                                    .height(8.)
                                    .corner_radius(4.)
                                    .background(if self.status == 1 {
                                        Color::rgb(40, 190, 135)
                                    } else {
                                        Color::rgb(222, 143, 42)
                                    }),
                                hint(match self.status {
                                    1 => tr("Motore attivo", "Engine running"),
                                    2 => tr("In pausa", "Paused"),
                                    _ => tr("Disconnesso", "Disconnected"),
                                }),
                            )),
                        )),
                    )),
                    nav(0, Symbol::Home, tr("Profili", "Profiles")),
                    nav(1, Symbol::Add, tr("Aggiungi gioco", "Add game")),
                    nav(2, Symbol::Setting, tr("Impostazioni", "Settings")),
                )),
                StackPanel::new().grid_row(1).spacing(6.).children((
                    btn(
                        c,
                        if self.status == 2 {
                            Symbol::Play
                        } else {
                            Symbol::Pause
                        },
                        if self.status == 2 {
                            tr("Riprendi", "Resume")
                        } else {
                            tr("Pausa", "Pause")
                        },
                        Msg::Pause,
                    )
                    .width(194.)
                    .height(36.),
                    btn(
                        c,
                        Symbol::Cancel,
                        tr("Esci da CursorLite", "Exit CursorLite"),
                        Msg::Quit,
                    )
                    .width(194.)
                    .style(ButtonStyle::Subtle),
                )),
            ));
        let page:View=match self.page{
 1=>StackPanel::new().spacing(14.).children((
 card(StackPanel::new().spacing(10.).children((label(tr("File eseguibile", "Game executable")),hint(tr("Seleziona il file .exe del gioco, anche se il gioco è chiuso.", "Choose the game's .exe file even if the game is closed.")),btn(c,Symbol::Document,tr("Scegli .exe", "Choose .exe"),Msg::Browse).style(ButtonStyle::Accent)))),
 card(StackPanel::new().spacing(12.).children((label(tr("Finestre aperte", "Open windows")),ComboBox::new().horizontal_alignment(HorizontalAlignment::Stretch).placeholder_text(tr("Seleziona una finestra", "Select a window")).items_source(self.apps.clone()).selected_index(self.pick).on_selection_changed(c.callback(Msg::Process)),row().children((btn(c,Symbol::Add,tr("Aggiungi", "Add"),Msg::Add),btn(c,Symbol::Refresh,tr("Aggiorna", "Refresh"),Msg::Refresh)))))),
 card(StackPanel::new().spacing(10.).children((label(tr("Importa da un backup", "Import from a backup")),hint(tr("Se hai una copia di settings.json, puoi recuperare i profili dei giochi mancanti. I profili già presenti restano invariati.", "Select a backup of settings.json to restore missing game profiles. Existing profiles stay unchanged.")),btn(c,Symbol::Import,tr("Importa profili", "Import profiles"),Msg::Import))))
 )).into(),
 2=>StackPanel::new().spacing(14.).children((
 self.update_card(c),
 card(StackPanel::new().spacing(12.).children((label(tr("Scorciatoia per la pausa", "Pause shortcut")),TextBox::new().text(&self.key).placeholder_text("Ctrl+Alt+F9").on_text_changed(c.callback(|v:std::rc::Rc<str>|Msg::Key(v.to_string()))),hint(tr("Combina Ctrl, Alt, Shift o Win con una lettera, un numero o F1–F24. Lascia vuoto per disattivare.", "Combine Ctrl, Alt, Shift or Win with a letter, a number or F1–F24. Leave blank to disable."))))),
 card(StackPanel::new().spacing(12.).children((option(tr("Tema", "Theme"),tr("Aspetto del pannello", "Window appearance"),ComboBox::new().automation_name(tr("Tema", "Theme")).width(165.).items_source([tr("Sistema", "System"),tr("Chiaro", "Light"),tr("Scuro", "Dark")]).selected_index(self.cfg.theme).on_selection_changed(c.callback(Msg::Theme))),option(tr("Avvia con Windows", "Start with Windows"),tr("Avvia solo il motore in background", "Start the engine in the background"),ToggleSwitch::new().on_content(tr("Attivato","On")).off_content(tr("Disattivato","Off")).automation_name(tr("Avvia con Windows", "Start with Windows")).is_on(self.boot).on_toggled(c.callback(Msg::Start))),option(tr("Registro attività", "Activity log"),tr("Eventi da conservare sul PC", "Events saved on this PC"),ComboBox::new().automation_name(tr("Registro attività", "Activity log")).width(165.).items_source([tr("Disattivato", "Off"),tr("Solo errori", "Errors only"),tr("Attività", "Activity")]).selected_index(self.cfg.log).on_selection_changed(c.callback(Msg::Log)))))),
 card(option(tr("Mantieni attivo alla chiusura", "Keep running on close"),if self.cfg.exit_on_close{tr("La X chiude CursorLite.", "Clicking X exits CursorLite.")}else{tr("CursorLite resta nell’area di notifica.", "CursorLite stays in the system tray.")},ToggleSwitch::new().on_content(tr("Attivato","On")).off_content(tr("Disattivato","Off")).automation_name(tr("Mantieni attivo alla chiusura", "Keep running on close")).is_on(!self.cfg.exit_on_close).on_toggled(c.callback(Msg::Background))))
 )).into(),
 _=>if let Some(p)=self.cfg.profiles.get(self.selected){
 let field=|i:usize,t:&str|NumberBox::new().header(t.to_owned()).horizontal_alignment(HorizontalAlignment::Stretch).minimum(0.).maximum(if i==4{2147483647.}else{32767.}).value(if i==4{p.interval as f64}else{p.margin[i]as f64}).on_value_changed(c.callback(move|v|Msg::Field(i,v)));
 let m=p.margin;
 let preview=Border::new().background(Color::rgb(22,39,68)).padding(12.).corner_radius(9.).width(210.).height(112.).content(
 Grid::new().children((
 Border::new().border_brush(Color::rgb(85,120,164)).border_thickness(1.).corner_radius(6.),
 Border::new().background(Color::rgb(31,66,106)).corner_radius(5.).border_thickness(1.5).border_brush(Color::rgb(91,204,255)).margin(Thickness::new(m[0].clamp(0,40) as f64,m[1].clamp(0,23) as f64,m[2].clamp(0,40) as f64,m[3].clamp(0,23) as f64)).content(
 Image::new().source_data(EncodedImage::from_static(include_bytes!("../assets/pointer.png"))).width(28.).height(28.))
 )));
 StackPanel::new().spacing(12.).children((
 card(Grid::new().columns([GridLength::Auto,GridLength::STAR]).column_spacing(16.).children((
 self.profile_icon(),
 StackPanel::new().grid_column(1).spacing(8.).children((
 Grid::new().column_spacing(12.).columns([GridLength::STAR,GridLength::Auto]).children((
 ComboBox::new().automation_name(tr("Gioco selezionato", "Selected game")).horizontal_alignment(HorizontalAlignment::Stretch).items_source(self.cfg.profiles.iter().map(|p|name(&p.path).to_owned())).selected_index(self.selected).on_selection_changed(c.callback(Msg::Select)),
 btn(c,Symbol::Remove,tr("Rimuovi", "Remove"),Msg::Remove).grid_column(1))),
 TextBlock::new().text(&p.path).font_size(12.).opacity(0.75).text_trimming(TextTrimming::CharacterEllipsis)))
 ))),
 card(StackPanel::new().spacing(14.).children((Grid::new().columns([GridLength::STAR,GridLength::Auto]).children((StackPanel::new().spacing(8.).width(280.).horizontal_alignment(HorizontalAlignment::Left).children((label(tr("Area del cursore", "Cursor area")),ComboBox::new().items_source([tr("Finestra del gioco", "Game window"),tr("Monitor intero", "Entire monitor")]).selected_index(p.monitor as usize).on_selection_changed(c.callback(Msg::Area)),hint(tr("Con Alt+Tab il cursore torna libero.", "Alt+Tab releases the cursor.")))),preview.grid_column(1))),label(tr("Margini interni (px)", "Inner margins (px)")),Grid::new().column_spacing(12.).columns([GridLength::STAR;4]).children((field(0,tr("Sinistra", "Left")),field(1,tr("Alto", "Top")).grid_column(1),field(2,tr("Destra", "Right")).grid_column(2),field(3,tr("Basso", "Bottom")).grid_column(3)))))),
 card(row().spacing(20.).children((field(4,tr("Controllo (ms)", "Check every (ms)")).width(160.),hint(tr("0 = automatico (16 ms). Ripristina il blocco solo se necessario.", "0 = automatic (16 ms). Restores the limit only when needed.")).width(335.).vertical_alignment(VerticalAlignment::Center))))
 )).into()
 }else{
 card(StackPanel::new().spacing(16.).children((Image::new().source_data(EncodedImage::from_static(include_bytes!("../assets/mark.png"))).width(76.).height(76.).margin(Thickness::new(0.,25.,0.,6.)),label(tr("Aggiungi il tuo primo gioco", "Add your first game")).horizontal_alignment(HorizontalAlignment::Center),hint(tr("Scegli l’eseguibile del gioco. Il cursore resta nell’area scelta mentre il gioco è in primo piano.", "Choose the game's executable. The cursor stays in the selected area while the game is in focus.")).width(390.).text_alignment(TextAlignment::Center),row().horizontal_alignment(HorizontalAlignment::Center).margin(Thickness::new(0.,6.,0.,28.)).children((btn(c,Symbol::Add,tr("Scegli .exe", "Choose .exe"),Msg::Browse).style(ButtonStyle::Accent),))))).into()
 }
 };
        let heading = match self.page {
            1 => tr("Aggiungi gioco", "Add game"),
            2 => tr("Impostazioni", "Settings"),
            _ => tr("Profili di gioco", "Game profiles"),
        };
        let header = Grid::new()
            .columns([GridLength::STAR, GridLength::Auto])
            .margin(Thickness::new(0., 0., 0., 12.))
            .children((
                title(heading).vertical_alignment(VerticalAlignment::Center),
                switcher,
            ));
        let footer = hint(&self.note).grid_row(2).margin(Thickness::new(
            0.,
            if self.note.is_empty() { 0. } else { 8. },
            0.,
            0.,
        ));
        let body = Grid::new()
            .rows([GridLength::Auto, GridLength::STAR, GridLength::Auto])
            .children((
                header,
                ScrollViewer::new().grid_row(1).content(page),
                footer,
            ));
        c.window_frame(
            "CursorLite",
            Grid::new()
                .margin(Thickness::new(16., 16., 22., 20.))
                .column_spacing(26.)
                .columns([GridLength::Pixel(194.), GridLength::STAR])
                .children((rail, Border::new().grid_column(1).content(body))),
        )
    }
}
pub(super) fn run() {
    unsafe {
        let m = CreateMutexW(null(), 0, w!("Local\\CursorLite.v2.Settings"));
        if m.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        if engine().is_null() {
            if std::env::current_exe()
                .and_then(|exe| std::process::Command::new(exe).arg("--tray").spawn())
                .is_err()
            {
                return;
            }
            for _ in 0..50 {
                if !engine().is_null() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50))
            }
        }
        if engine().is_null() {
            return;
        }
        if let Err(e) = App::run_component::<Panel>(()) {
            MessageBoxW(
                null_mut(),
                wide(&e.to_string()).as_ptr(),
                w!("CursorLite"),
                MB_ICONERROR,
            );
        } else if !RESTARTED.load(Ordering::Relaxed)
            && load().is_ok_and(|cfg| cfg.exit_on_close)
            && !engine().is_null()
        {
            PostMessageW(engine(), WM_CLOSE, 0, 0);
        }
    }
}
