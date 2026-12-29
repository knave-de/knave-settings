mod apps;
mod config;
mod displays;
mod environment;
mod forms;
mod layout;
mod wallpaper;

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    process::Command,
    sync::Arc,
};

use forms::{Edit, Op, Path, get, get_mut, path, set};
use knave_app::{AppContext, AppResult, Application, ThemeProvider, ThemeSelection};
use knave_config::{Config, ConfigDocument, WallpaperFit};
use knave_ui::{HeadingLevel, ImageFit, ImageStyle, UiImage, toolkit::*};
use toml::Value;

const OPEN_APPEARANCE: u64 = 19;
const UNDO_IMPORT: u64 = 20;
const UNDO_ENV: u64 = 21;
const FILTER: u64 = 18;
const MOVE_MODULE: u64 = 760;
const SAVE: u64 = 1;
const REVERT: u64 = 2;
const STATUS: u64 = 3;
const BROWSE: u64 = 4;
const DEFAULT_WALLPAPER: u64 = 5;
const BROWSER_INPUT: u64 = 6;
const BROWSER_OPEN: u64 = 7;
const BROWSER_UP: u64 = 8;
const BROWSER_CANCEL: u64 = 9;
const POLICY_INPUT: u64 = 10;
const POLICY_ADD: u64 = 11;
const SESSION_OPTIONS: u64 = 17;
const NAV: u64 = 100;
const WINDOW_TAB: u64 = 150;
const BAR_TAB: u64 = 170;
const DISPLAY_TAB: u64 = 180;
const REFRESH_DISPLAYS: u64 = 183;
const OPEN_DISPLAY_RULES: u64 = 184;
const RULE_TAB: u64 = 160;
const INPUT_TAB: u64 = 190;
const NIGHT_SCHEDULE: u64 = 192;
const SYSTEM_PREVIEW: u64 = 193;
const BROWSER_ENTRY: u64 = 10_000;
const LOGO_DARK_SVG: &str = include_str!("../data/icons/knave-logo-dark.svg");
const LOGO_LIGHT_SVG: &str = include_str!("../data/icons/knave-logo-light.svg");
const BRAND_LOGO: u64 = 943;

const CSS: &str = "
.plain { background-color:transparent; }
.muted { color:var(--text-secondary); font-size:13px; }
.zone { border:1px solid var(--border); padding:7px; gap:5px; background-color:transparent; }
.module { border:1px solid var(--border); border-radius:6px; padding:4px; font-size:14px; }
.module:selected { border-color:var(--accent); }
.tabs { background-color:transparent; border-bottom:1px solid var(--border); }
.tabs selectable { background-color:transparent; color:var(--text-secondary); border:0px solid transparent; border-radius:0px; padding:6px 1px; font-size:14px; }
.tabs selectable:selected { color:var(--accent); border-bottom:2px solid var(--accent); background-color:transparent; }
.bar-preview { border:1px solid var(--border); background-color: var(--surface-sunken); border-radius: 4px; padding: 8px; gap: 8px; }
.effect-row { padding: 5px 0px; }
.settings-group { border:1px solid var(--border); padding: 15px 17px; gap: 10px; background-color: var(--surface-raised); border-radius: 10px; }
.settings-row { border-top:1px solid var(--border); padding:9px 0px 0px; gap: 14px; background-color: transparent; }
.settings-label { padding: 10px 0px; }
.settings-input { text-align: left; }
.settings-details { padding: 4px 0px 4px 10px; gap: 6px; background-color: transparent; }
.settings-details selectable, .app-option { text-align: left; }
.app-row { padding: 4px 8px; background-color: var(--canvas); border-radius: 6px; }
.window-tabs { background-color: transparent; }
.monitor-map { border:1px solid var(--border); background-color: var(--canvas); border-radius: 8px; }
.monitor-tile { border:1px solid var(--accent); background-color: var(--surface-selected); border-radius: 4px; }
.monitor-tile text { text-align: center; }
.wallpaper-frame { background-color: #000000; border-radius: 10px; }
.settings-footer { border-top:1px solid var(--border); background-color: var(--surface-raised); }
";

struct Page {
    title: &'static str,
    fields: &'static [&'static str],
    hint: &'static str,
}

const DISPLAY_TABS: &[(&str, &[&str])] = &[
    (
        "Arrangement",
        &[
            "compositor.output.mirror",
            "compositor.output.layout",
            "compositor.scale",
        ],
    ),
    ("Display rules", &["compositor.output.display"]),
    ("Wallpaper", &["shell.wallpaper.fit"]),
];

const PAGES: &[Page] = &[
    Page {
        title: "Appearance",
        fields: &["appearance.theme"],
        hint: "Leave the custom theme name blank to use the built-in Knave theme.",
    },
    Page {
        title: "Display",
        fields: &[],
        hint: "",
    },
    Page {
        title: "Status bar",
        fields: &[],
        hint: "",
    },
    Page {
        title: "Windows",
        fields: &[],
        hint: "",
    },
    Page {
        title: "Workspaces",
        fields: &["compositor.workspace"],
        hint: "",
    },
    Page {
        title: "Window rules",
        fields: &[],
        hint: "Choose where an app opens and how its windows are placed. Specific rules can match a window title.",
    },
    Page {
        title: "Input & devices",
        fields: &[],
        hint: "",
    },
    Page {
        title: "Keyboard",
        fields: &[
            "compositor.keyboard.layout",
            "compositor.keyboard.variant",
            "compositor.keyboard.options",
            "compositor.keyboard.repeat_delay_ms",
            "compositor.keyboard.repeat_rate",
        ],
        hint: "Enter up to four XKB layouts separated by commas (e.g. us,de). Blank text uses system defaults.",
    },
    Page {
        title: "Shortcuts",
        fields: &["compositor.modkey", "compositor.bind"],
        hint: "Custom bindings replace defaults with the same keys. Screenshot actions have no default shortcuts; add bindings here or call knave dispatch.",
    },
    Page {
        title: "Gestures",
        fields: &["compositor.gesture.bind"],
        hint: "Three-finger swipes switch workspaces horizontally and open or close Overview vertically.",
    },
    Page {
        title: "Notifications",
        fields: &["notifications"],
        hint: "Choose which displays show passive banners. Matching output names support * and ? wildcards; output names are required for matching mode.",
    },
    Page {
        title: "Screen lock",
        fields: &[
            "compositor.idle_lock_seconds",
            "compositor.locked_power_off_seconds",
        ],
        hint: "Use 0 to disable either timer. Ctrl+Alt+L locks the screen by default.",
    },
    Page {
        title: "Accessibility",
        fields: &["portal.reduced_motion"],
        hint: "Reduced motion applies to supported apps and workspace transitions. Theme, contrast, and accent follow Appearance.",
    },
    Page {
        title: "Quick settings",
        fields: &[],
        hint: "",
    },
    Page {
        title: "Startup & dock",
        fields: &[],
        hint: "",
    },
    Page {
        title: "Environment",
        fields: &[],
        hint: "Variables for apps started by Knave. They add to or replace Knave's Wayland defaults. Restart running apps to pick up changes.",
    },
    Page {
        title: "Updates",
        fields: &["updates"],
        hint: "Checks periodically for newer Knave releases and notifies once per version. The release channel comes from the install record.",
    },
    Page {
        title: "Review changes",
        fields: &[],
        hint: "Review pending settings before applying them. Revert discards all pending edits.",
    },
];

const BAR_TABS: &[(&str, &[&str])] = &[
    (
        "General",
        &[
            "shell.bar.position",
            "shell.bar.outputs",
            "shell.bar.height",
            "shell.bar.autohide",
            "shell.bar.clock.format",
            "shell.bar.workspaces.show",
            "shell.bar.tray.max_visible",
        ],
    ),
    (
        "Layout",
        &["shell.bar.left", "shell.bar.center", "shell.bar.right"],
    ),
    ("Indicators", &["shell.bar.system.items"]),
];

const RULE_TABS: &[(&str, &[&str])] = &[
    ("App-wide rules", &["compositor.window_rules.application"]),
    ("Specific windows", &["compositor.window_rules.rule"]),
];

const TILING_TAB: usize = 1;

const WINDOW_TABS: &[(&str, &[&str])] = &[
    (
        "Behavior",
        &[
            "compositor.titlebar.enabled",
            "session.window_controls",
            "compositor.focus_cycle_order",
            "compositor.switch_to_new_window_workspace",
        ],
    ),
    ("Tiling layout", &[]),
    (
        "Borders & gaps",
        &[
            "compositor.appearance.border.width",
            "compositor.appearance.border.radius",
            "compositor.appearance.gaps.inner",
            "compositor.appearance.gaps.outer",
        ],
    ),
    (
        "Active windows",
        &[
            "compositor.appearance.focused.opacity",
            "compositor.appearance.focused.border_color",
            "compositor.appearance.focused.blur",
            "compositor.appearance.focused.shadows",
        ],
    ),
    (
        "Inactive windows",
        &[
            "compositor.appearance.unfocused.opacity",
            "compositor.appearance.unfocused.border_color",
            "compositor.appearance.unfocused.blur",
            "compositor.appearance.unfocused.shadows",
        ],
    ),
    (
        "By layout",
        &[
            "compositor.appearance.views.tiled",
            "compositor.appearance.views.floating",
            "compositor.appearance.views.maximized",
        ],
    ),
];

struct Settings {
    scene: Scene,
    file: PathBuf,
    baseline: Value,
    draft: Value,
    layout_defaults: config::LayoutDefaults,

    column_width: f32,
    filter: String,
    module_pick: Option<u64>,
    layout_size_preview: Option<u8>,
    edits: HashMap<Path, Edit>,
    expanded: HashSet<Path>,
    actions: HashMap<ElementId, Op>,
    page: usize,
    status: String,
    loaded: bool,
    browser: Option<wallpaper::Browser>,
    import: Option<wallpaper::Import>,
    preview: Option<(String, Result<UiImage, String>)>,
    logo_dark: Option<UiImage>,
    logo_light: Option<UiImage>,
    logo_theme: Theme,
    app_id: String,
    /// Names reported by `knave devices`; `None` when detection failed.
    devices: Option<Vec<String>>,
    catalog: knave_apps::Catalog,
    picker: Option<apps::Picker>,
    input_tab: usize,
    system_preview: bool,
    display_tab: usize,
    displays: Option<Vec<displays::Display>>,
    window_tab: usize,
    bar_tab: usize,
    rule_tab: usize,
    session_options: bool,
    environment: Result<environment::Environment, String>,
}

impl Settings {
    fn new(file: PathBuf) -> AppResult<Self> {
        let defaults = Value::try_from(Config::default())?;
        let mut app = Self {
            scene: Scene::new(Element::new(999, Widget::Panel))?,
            file,
            baseline: defaults.clone(),
            draft: defaults,
            layout_defaults: config::LayoutDefaults::default(),

            column_width: 758.,
            filter: String::new(),
            module_pick: None,
            layout_size_preview: None,
            edits: HashMap::new(),
            expanded: HashSet::new(),
            actions: HashMap::new(),
            page: 0,
            status: String::new(),
            loaded: false,
            browser: None,
            import: None,
            preview: None,
            logo_dark: load_logo(false),
            logo_light: load_logo(true),
            logo_theme: Theme::Dark,
            app_id: String::new(),
            devices: None,
            catalog: knave_apps::Catalog::load().unwrap_or_default(),
            picker: None,
            input_tab: 0,
            system_preview: false,
            display_tab: 0,
            displays: None,
            window_tab: 0,
            bar_tab: 0,
            rule_tab: 0,
            session_options: false,
            environment: Err(String::new()),
        };
        app.load();
        app.scene.set_stylesheet(&format!("{CSS}{}", layout::CSS))?;
        app.render()?;
        Ok(app)
    }

    fn load(&mut self) {
        self.module_pick = None;
        match config::load(&self.file) {
            Ok(snapshot) => {
                self.baseline = snapshot.values.clone();
                self.draft = snapshot.values;
                self.layout_defaults = snapshot.layout_defaults;
                self.layout_size_preview = None;
                self.edits.clear();
                self.expanded.clear();
                self.import = None;
                self.preview = None;
                self.loaded = true;
                self.status.clear();
                self.environment = environment::Environment::load(&self.file, &self.draft)
                    .map_err(|error| error.to_string());
            }
            Err(error) => {
                self.loaded = false;
                self.status = format!("Could not load {}. {error}", self.file.display());
            }
        }
    }

    fn flush_edits(&mut self) -> config::Result<()> {
        let edits = self
            .edits
            .iter()
            .map(|(path, edit)| {
                let value = edit
                    .value()
                    .map_err(|error| format!("{}: {error}", forms::field_name(path)))?;
                Ok::<_, Box<dyn std::error::Error>>((path.clone(), value))
            })
            .collect::<config::Result<Vec<_>>>()?;
        for (path, value) in edits {
            set(&mut self.draft, &path, value);
        }
        self.edits.clear();
        Ok(())
    }

    fn save(&mut self) -> config::Result<String> {
        self.flush_edits()?;
        if let Ok(environment) = &self.environment {
            environment.validate()?;
        }
        let mut draft = self.draft.clone();
        validate_shortcut_conflicts(&self.baseline, &draft)?;
        let imported = self
            .import
            .as_ref()
            .map(wallpaper::Import::persist)
            .transpose()?;
        let saved = (|| {
            if let Some(image) = &imported {
                let image = image
                    .to_str()
                    .ok_or("Wallpaper storage path must be valid UTF-8.")?;
                set(
                    &mut draft,
                    &path("shell.wallpaper.image"),
                    Some(Value::String(image.into())),
                );
            }
            config::save(&self.file, &self.baseline, &draft, config::knave_check)
        })();
        let saved = match saved {
            Ok(saved) => saved,
            Err(error) => {
                if let Some(path) = imported {
                    let _ = std::fs::remove_file(path);
                }
                return Err(error);
            }
        };
        self.baseline = saved.values.clone();
        self.draft = saved.values;
        self.layout_defaults = saved.layout_defaults;
        self.import = None;
        self.preview = None;
        if let Ok(environment) = &mut self.environment {
            environment
                .save()
                .map_err(|error| format!("Settings saved. Environment not saved: {error}"))?;
        }
        let output = Command::new("knave").arg("reload").output();
        Ok(match output {
            Ok(result) if result.status.success() => "Settings saved and reloaded.".into(),
            Ok(result) => {
                let error = String::from_utf8_lossy(&result.stderr);
                let detail = if error.trim().is_empty() {
                    result.status.to_string()
                } else {
                    error.trim().into()
                };
                format!("Settings saved. Reload failed: {detail}")
            }
            Err(error) => format!("Settings saved. Could not run knave reload: {error}"),
        })
    }

    fn review_view(&mut self) -> Vec<Element> {
        let changes = changed_values(&self.baseline, &self.draft, Vec::new());
        let mut rows = Vec::new();
        if self.import.is_some() {
            rows.push(review_row(
                78010,
                "Wallpaper",
                "Wallpaper selection changed",
                UNDO_IMPORT,
            ));
        }
        if self.environment.as_ref().is_ok_and(|e| e.changed()) {
            rows.push(review_row(
                78020,
                "Session variables",
                "Environment file changed",
                UNDO_ENV,
            ));
        }
        if changes.is_empty() && rows.is_empty() {
            rows.push(text(72, "All settings are up to date."));
        }
        rows.extend(
            changes
                .into_iter()
                .enumerate()
                .map(|(index, (key, before, after))| {
                    let undo = 130_000 + index as u64;
                    let label = key
                        .iter()
                        .rev()
                        .take(2)
                        .rev()
                        .filter_map(|part| match part {
                            forms::Part::Key(name) => Some(forms::title(name)),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                        .join(" · ");
                    self.actions.insert(ElementId(undo), Op::Undo(key));
                    review_row(
                        100_000 + index as u64 * 4,
                        &label,
                        &format!("{before}  →  {after}"),
                        undo,
                    )
                }),
        );
        vec![card(70, "Pending changes", rows)]
    }

    fn device_names(&mut self) {
        self.devices = Command::new("knave")
            .arg("devices")
            .output()
            .ok()
            .filter(|output| output.status.success())
            .and_then(|output| {
                let value = serde_json::from_slice::<serde_json::Value>(&output.stdout).ok()?;
                let mut names = Vec::new();
                for entry in value.get("payload")?.as_array()? {
                    if let Some(name) = entry.get("name").and_then(|name| name.as_str())
                        && !names.iter().any(|known| known == name)
                    {
                        names.push(name.to_owned());
                    }
                }
                Some(names)
            });
    }

    fn open_path(&mut self, path: PathBuf) -> config::Result<()> {
        if path.is_dir() {
            self.browser = Some(wallpaper::Browser::open(path)?);
        } else {
            self.import = Some(wallpaper::Import::open(&path)?);
            self.browser = None;
        }
        Ok(())
    }

    fn wallpaper(&mut self) -> config::Result<Vec<Element>> {
        let mut typed = Config::default();
        let mut appearance = self.draft["appearance"].clone();
        let theme_name = path("appearance.theme.theme");
        if let Some(edit) = self.edits.get(&theme_name)
            && let Ok(name) = edit.value()
            && name.as_ref().and_then(Value::as_str).is_none_or(|name| {
                name.bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            })
        {
            set(&mut appearance, &theme_name[1..], name);
        }
        typed.appearance = appearance.try_into()?;
        typed.shell.wallpaper = self.draft["shell"]["wallpaper"].clone().try_into()?;
        let effective = wallpaper::effective(&typed);
        let (message, image) = if let Some(import) = &self.import {
            (
                format!("Selected for import · {}", import.name),
                Some(import.preview.clone()),
            )
        } else if let Some(effective) = effective {
            let theme_default = effective.source == knave_config::WallpaperSource::ThemeDefault;
            if self
                .preview
                .as_ref()
                .is_some_and(|(path, _)| path != &effective.image)
            {
                self.preview = None;
            }
            let (file, image) = self.preview.get_or_insert_with(|| {
                let image = wallpaper::load_preview(std::path::Path::new(&effective.image))
                    .map_err(|error| error.to_string());
                (effective.image.clone(), image)
            });
            match image {
                Ok(image) => {
                    let label = if theme_default {
                        "Theme default".into()
                    } else {
                        std::path::Path::new(file)
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into()
                    };
                    (label, Some(image.clone()))
                }
                Err(error) => (format!("Cannot preview {file}. {error}"), None),
            }
        } else {
            (
                "This theme has no installed default wallpaper.".into(),
                None,
            )
        };
        let fit = match typed.shell.wallpaper.fit {
            WallpaperFit::Cover => ImageFit::Cover,
            WallpaperFit::Contain => ImageFit::Contain,
            WallpaperFit::Stretch => ImageFit::Stretch,
        };
        let image = image.map(|image| {
            Element::new(
                33,
                Widget::Image(
                    image,
                    ImageStyle {
                        fit,
                        ..Default::default()
                    },
                ),
            )
            .layout(Layout::new().height(Length::Fill))
        });
        let mut default = footer_button(
            DEFAULT_WALLPAPER,
            "Use theme default",
            ButtonVariant::Secondary,
        )
        .layout(Layout::new().width(Length::Auto).min_width(176.0));
        default.enabled = self.import.is_some() || typed.shell.wallpaper.image.is_some();
        Ok(vec![
            Element::new(34, Widget::Panel)
                .class("wallpaper-frame")
                .layout(Layout::new().height(Length::Px((self.column_width - 36.) * 0.375)))
                .children(image.into_iter().collect()),
            Element::new(36, Widget::Panel)
                .class("plain")
                .layout(Layout::new().flow(Flow::Row).align(Align::Center))
                .children(vec![
                    text(35, message),
                    footer_button(BROWSE, "Import wallpaper…", ButtonVariant::Secondary)
                        .layout(Layout::new().width(Length::Auto).min_width(176.0)),
                    default,
                ]),
        ])
    }

    fn render(&mut self) -> AppResult {
        self.actions.clear();
        let page = &PAGES[self.page];
        let browsing = self.browser.is_some() || self.picker.is_some();
        let (heading, content, scroll) = if let Some(browser) = &self.browser {
            ("Import wallpaper", browser_view(browser)?, 600)
        } else if let Some(picker) = &self.picker {
            let edit = match self.scene.widget(ElementId(apps::SEARCH)) {
                Some(Widget::TextInput(edit)) => edit.clone(),
                _ => TextEdit::new(&picker.query)?,
            };
            (
                picker.list.title(),
                apps::picker(picker, &self.catalog, &self.draft, edit),
                601,
            )
        } else if self.loaded {
            let mut content = Vec::new();
            if page.title == "Review changes" {
                content.extend(self.review_view());
            }

            if page.title == "Environment" {
                content.extend(self.environment_view()?);
            }
            let mut fields = page.fields;
            if page.title == "Input & devices" {
                let input_tabs: &[(&str, &[&str])] = &[
                    ("Defaults", &["compositor.input"]),
                    ("Device rules", &["compositor.device"]),
                ];
                content.push(tabs(87, INPUT_TAB, input_tabs, self.input_tab));
                fields = input_tabs[self.input_tab].1;
            }
            if page.title == "Display" {
                fields = DISPLAY_TABS[self.display_tab].1;
                content.push(tabs(84, DISPLAY_TAB, DISPLAY_TABS, self.display_tab));
            }
            let mirrored = get(&self.draft, &path("compositor.output.mirror"))
                .and_then(Value::as_bool)
                == Some(true);
            if page.title == "Display" {
                match self.display_tab {
                    0 => {}
                    1 if mirrored => {
                        fields = &[];
                        content.push(text(40, "Turn off mirroring in Arrangement to edit display rules."));
                    }
                    1 => content.push(text(40, "Rules apply from top to bottom. Later matches override earlier settings. Use * or ? for resolution, refresh policy and workspaces. Rotation, scale and position need an exact connector.")),
                    _ => content.extend(self.wallpaper()?),
                }
            }
            if page.title == "Workspaces" {
                let mode =
                    get(&self.draft, &path("compositor.workspace.mode")).and_then(Value::as_str);
                if mirrored {
                    fields = &[];
                }
                let hint = if mirrored {
                    "Mirrored displays share a workspace list. These switching modes apply to extended displays."
                } else {
                    match mode {
                        Some("synchronized") => {
                            "Switch all displays to the same workspace number together. Each display keeps its own windows."
                        }
                        Some("globally_unique") => {
                            "Workspace numbers are unique across displays. A numbered shortcut focuses the display that owns that workspace."
                        }
                        _ => {
                            "Each display has its own workspace numbers. Workspace shortcuts operate on the focused display."
                        }
                    }
                };
                content.push(text(41, hint));
            }
            if page.title == "Status bar" {
                fields = BAR_TABS[self.bar_tab].1;
                content.push(tabs(83, BAR_TAB, BAR_TABS, self.bar_tab));
                if self.bar_tab != 0 {
                    content.push(forms::bar_preview(&self.draft));
                    if self.system_preview {
                        content.push(forms::indicator_preview(&self.draft));
                    }
                }
            }
            if page.title == "Windows" {
                fields = WINDOW_TABS[self.window_tab].1;
                content.push(tabs(81, WINDOW_TAB, WINDOW_TABS, self.window_tab));
                if self.window_tab == TILING_TAB {
                    content.push(layout::editor(
                        &self.draft,
                        self.layout_defaults.values,
                        self.layout_size_preview,
                    )?);
                }
            }
            if page.title == "Window rules" {
                fields = RULE_TABS[self.rule_tab].1;
                content.push(tabs(82, RULE_TAB, RULE_TABS, self.rule_tab));
            }
            if page.title == "Startup & dock" {
                content.extend([apps::List::Startup, apps::List::Dock].map(|list| {
                    apps::managed_list(list, &self.catalog, &self.draft, &mut self.actions)
                }));
                content.push(
                    Element::new(
                        SESSION_OPTIONS,
                        Widget::Selectable {
                            label: if self.session_options {
                                "▾  Advanced session settings"
                            } else {
                                "▸  Advanced session settings"
                            }
                            .into(),
                            selected: self.session_options,
                        },
                    )
                    .class("app-option"),
                );
                if self.session_options {
                    fields = &[
                        "shell.start_bar",
                        "shell.start_overview_service",
                        "portal.enabled",
                        "session.restart_on_failure",
                        "session.backend",
                    ];
                }
            }
            let mut form = forms::Form {
                catalog: &self.catalog,
                draft: &self.draft,
                edits: &self.edits,
                expanded: &self.expanded,
                actions: &mut self.actions,
                devices: self.devices.as_deref(),
                displays: self.displays.as_deref().unwrap_or_default(),
            };
            if page.title == "Quick settings" {
                content.extend(form.quick_settings()?);
            } else if page.title == "Windows" && self.window_tab == WINDOW_TABS.len() - 1 {
                content.push(form.effects_matrix()?);
            } else if page.title == "Display" && self.display_tab == 0 {
                content.push(displays::inventory(
                    self.displays.as_deref(),
                    &self.draft,
                    &self.edits,
                    form.actions,
                    mirrored,
                ));
                let single = self.displays.as_deref().and_then(|d| {
                    if let [display] = d {
                        Some(display)
                    } else {
                        None
                    }
                });
                let settings = single
                    .map(|d| format!("{} settings", d.label()))
                    .unwrap_or_else(|| "Display settings".into());
                let mut scale = form.preset(
                    fields[2],
                    "Scale",
                    vec![
                        ("1", Value::Float(1.)),
                        ("1.25", Value::Float(1.25)),
                        ("1.5", Value::Float(1.5)),
                        ("2", Value::Float(2.)),
                    ],
                )?;
                if let Some(d) = single {
                    scale.push(
                        text(
                            76202,
                            format!("Applies to {} unless overridden by a rule.", d.name),
                        )
                        .class("muted"),
                    );
                }
                content.push(card(76204, &settings, scale));
                let mut defaults =
                    form.fields(if mirrored { &fields[..1] } else { &fields[..2] })?;
                if mirrored {
                    defaults.push(text(40,"Mirrored displays share the primary display’s workspace. Turn off mirroring to edit the extended layout."));
                }
                content.push(card(76206, "Arrangement defaults", defaults));
            } else {
                match (page.title, self.bar_tab, self.window_tab) {
                    ("Appearance", _, _) => {
                        content.extend(form.fields(fields)?);
                        let theme = &self.draft["appearance"]["theme"];
                        let values = ["mode", "chroma", "contrast"]
                            .map(|key| forms::title(theme[key].as_str().unwrap_or_default()));
                        content.push(
                            Element::new(77000, Widget::Panel)
                                .class("monitor-map")
                                .layout(Layout::new().padding(16.))
                                .children(vec![text(
                                    77001,
                                    format!("Preview: {}", values.join(" · ")),
                                )]),
                        );
                    }
                    ("Gestures", _, _) => {
                        content.push(form.gestures()?);
                        content.extend(form.fields(fields)?);
                    }
                    ("Input & devices", _, _) if self.input_tab == 0 => {
                        content.push(card(
                            77000,
                            "Pointer",
                            form.fields(&[
                                "compositor.input.mouse_natural_scroll",
                                "compositor.input.focus_follows_mouse",
                            ])?,
                        ));
                        content.push(card(
                            77002,
                            "Touchpad",
                            form.fields(&[
                                "compositor.input.tap_to_click",
                                "compositor.input.touchpad_natural_scroll",
                            ])?,
                        ));
                        content.push(card(
                            77004,
                            "Virtual devices",
                            form.fields(&[
                                "compositor.input.allow_virtual_keyboard",
                                "compositor.input.allow_virtual_pointer",
                            ])?,
                        ));
                    }
                    ("Notifications", _, _) => {
                        let mut routing = vec!["notifications.banner_monitor"];
                        if self.draft["notifications"]["banner_monitor"].as_str() == Some("outputs")
                        {
                            routing.push("notifications.banner_outputs");
                        }
                        routing.push("notifications.max_banner_outputs");
                        content.push(card(77000, "Banner routing", form.fields(&routing)?));
                        let mut policies = form.fields(&["notifications.app"])?;
                        policies[0].children.insert(
                            1,
                            Element::new(38, Widget::Panel)
                                .class("settings-row")
                                .layout(Layout::new().flow(Flow::Row))
                                .children(vec![
                                    Element::new(
                                        POLICY_INPUT,
                                        Widget::TextInput(
                                            TextEdit::new(&self.app_id)?
                                                .with_placeholder("Application ID")?,
                                        ),
                                    ),
                                    small_button(
                                        POLICY_ADD,
                                        "Add policy",
                                        ButtonVariant::Secondary,
                                    ),
                                ]),
                        );
                        content.extend(policies);
                        content.push(card(
                            77002,
                            "Banners & history",
                            form.fields(&[
                                "notifications.enabled",
                                "notifications.banner_timeout_ms",
                                "notifications.max_banners",
                                "notifications.critical_in_dnd",
                                "notifications.history_days",
                                "notifications.history_limit",
                            ])?,
                        ));
                    }
                    ("Status bar", 1, _) => content.extend(forms::module_editor(
                        &self.draft,
                        form.actions,
                        self.module_pick,
                        self.column_width,
                    )?),
                    ("Status bar", 0, _) => {
                        content.push(card(77000, "Placement", form.fields(fields)?))
                    }
                    ("Windows", _, 0) => {
                        content.push(card(77000, "Titlebars", form.fields(&fields[..2])?));
                        content.push(card(77002, "Focus & switching", form.fields(&fields[2..])?));
                    }
                    ("Windows", _, 3 | 4) => {
                        let mut rows = form.fields(&fields[..2])?;
                        let opacity = self
                            .edits
                            .get(&path(fields[0]))
                            .and_then(|edit| edit.text.parse::<f32>().ok())
                            .or_else(|| {
                                get(&self.draft, &path(fields[0]))
                                    .and_then(Value::as_integer)
                                    .map(|v| v as f32)
                            })
                            .unwrap_or(100.);
                        rows.insert(
                            0,
                            Element::new(78100, Widget::Panel)
                                .class("monitor-map")
                                .layout(Layout::new().padding(16.).align(Align::Center))
                                .children(vec![
                                    Element::new(78101, Widget::Panel)
                                        .class("monitor-tile")
                                        .style(Style {
                                            opacity: (opacity / 100.).clamp(0., 1.),
                                            ..Default::default()
                                        })
                                        .layout(
                                            Layout::new()
                                                .width(Length::Px(260.))
                                                .height(Length::Px(115.))
                                                .justify(Justify::Center),
                                        )
                                        .children(vec![text(78102, "Sample window")]),
                                ]),
                        );
                        content.push(card(
                            77000,
                            if self.window_tab == 3 {
                                "Active window preview"
                            } else {
                                "Inactive window preview"
                            },
                            rows,
                        ));
                        content.extend(form.fields(&fields[2..])?);
                    }
                    ("Keyboard", _, _) => {
                        let mut typing = form.preset(
                            fields[0],
                            "Keyboard layout",
                            [
                                ("System default", ""),
                                ("English (US)", "us"),
                                ("English (UK)", "gb"),
                                ("Nepali", "np"),
                                ("Hindi", "in"),
                                ("French", "fr"),
                                ("German", "de"),
                                ("Spanish", "es"),
                                ("Japanese", "jp"),
                            ]
                            .into_iter()
                            .map(|(name, code)| (name, Value::String(code.into())))
                            .collect(),
                        )?;
                        typing.extend(
                            form.preset(
                                fields[1],
                                "Key arrangement",
                                [
                                    ("Default", ""),
                                    ("Dvorak", "dvorak"),
                                    ("Colemak", "colemak"),
                                    ("International", "intl"),
                                ]
                                .into_iter()
                                .map(|(name, code)| (name, Value::String(code.into())))
                                .collect(),
                            )?,
                        );
                        typing.extend(form.fields(&fields[2..3])?);
                        content.push(card(77000, "Typing", typing));
                        content.push(card(77002, "Key repeat", form.fields(&fields[3..])?));
                    }
                    ("Accessibility", _, _) => {
                        content.push(card(77000, "Motion", form.fields(fields)?));
                        content.push(card(
                            77002,
                            "Visual appearance",
                            vec![forms::row(
                                &path("open-theme"),
                                "Theme and contrast",
                                small_button(
                                    OPEN_APPEARANCE,
                                    "Open Appearance",
                                    ButtonVariant::Secondary,
                                ),
                            )],
                        ));
                    }
                    ("Screen lock", _, _) => {
                        content.push(card(77000, "Inactivity", form.fields(fields)?))
                    }
                    ("Display", _, _) if self.display_tab == 2 => {
                        let mut wallpaper = content.split_off(1);
                        wallpaper.extend(form.fields(fields)?);
                        content.push(card(77000, "Desktop wallpaper", wallpaper));
                    }
                    ("Shortcuts", _, _) => {
                        content.push(card(77000, "Modifier key", form.fields(&fields[..1])?));
                        content.extend(form.fields(&fields[1..])?);
                    }
                    _ => content.extend(form.fields(fields)?),
                }
            }
            if !page.hint.is_empty()
                && !matches!(
                    page.title,
                    "Review changes"
                        | "Window rules"
                        | "Shortcuts"
                        | "Appearance"
                        | "Accessibility"
                        | "Gestures"
                )
            {
                content.push(text(30, page.hint).class("muted"));
            }
            if page.title == "Workspaces" && !mirrored {
                content.push(form.workspace_policies()?);
            }
            (
                page.title,
                content,
                match page.title {
                    "Display" => 340 + self.display_tab as u64,
                    "Status bar" => 330 + self.bar_tab as u64,
                    "Windows" => 300 + self.window_tab as u64,
                    "Window rules" => 320 + self.rule_tab as u64,
                    _ => 200 + self.page as u64,
                },
            )
        } else {
            (
                "Configuration unavailable",
                vec![text(
                    39,
                    "Fix the configuration file, then choose Revert to try loading it again.",
                )],
                500,
            )
        };
        let query = self.filter.trim().to_lowercase();
        let mut navigation = Vec::new();
        let mut last = None;
        for (index, item) in PAGES.iter().enumerate() {
            let terms = match item.title {
                "Display" => "arrangement wallpaper monitor scale mirror display rules resolution",
                "Status bar" => "general layout indicators clock modules tray",
                "Windows" => {
                    "behavior tiling layout borders gaps active inactive windows blur shadows opacity by layout"
                }
                "Input & devices" => "defaults device rules mouse pointer touchpad",
                "Window rules" => "app-wide rules specific windows",
                "Quick settings" => "night light battery charge limit",
                "Shortcuts" => "bindings modifier mod",
                "Screen lock" => "inactivity timers",
                "Appearance" => "theme color contrast",
                "Startup & dock" => "session login apps",
                _ => "",
            };
            if !format!("{} {} {}", item.title, terms, item.fields.join(" "))
                .to_lowercase()
                .contains(&query)
            {
                continue;
            }
            let group = section(index);
            if last != Some(group) {
                navigation.push(Element::sidebar_heading(910 + index as u64, group));
                last = Some(group);
            }
            let mut button = Element::sidebar_item(
                NAV + index as u64,
                item.title,
                self.page == index && !browsing,
            );
            button.enabled = self.loaded;
            navigation.push(button);
        }
        if navigation.is_empty() {
            navigation.push(text(940, "No matching pages."));
        }
        let filter = match self.scene.widget(ElementId(FILTER)) {
            Some(Widget::TextInput(edit)) if edit.text() == self.filter => edit.clone(),
            _ => TextEdit::new(&self.filter)?.with_placeholder("Filter pages")?,
        };
        let mut pending = self.draft.clone();
        let mut invalid = 0;
        for (key, edit) in &self.edits {
            match edit.value() {
                Ok(value) => set(&mut pending, key, value),
                Err(_) => invalid += 1,
            }
        }
        let count = changed_values(&self.baseline, &pending, vec![]).len()
            + invalid
            + usize::from(self.import.is_some())
            + usize::from(self.environment.as_ref().is_ok_and(|e| e.changed()));
        let dirty = count > 0;
        let review = page.title == "Review changes";
        let caption = if review {
            "Apply changes".to_string()
        } else if dirty {
            format!("Review changes ({count})")
        } else {
            "Review changes".into()
        };
        let mut save = footer_button(SAVE, &caption, ButtonVariant::Primary)
            .layout(Layout::new().width(Length::Px(205.)));
        save.enabled = self.loaded && dirty;
        let mut revert = small_button(REVERT, "Revert", ButtonVariant::Ghost);
        revert.enabled = dirty || !self.loaded;
        let footer_buttons = if self.picker.is_some() {
            vec![footer_button(
                apps::CANCEL,
                "Back",
                ButtonVariant::Secondary,
            )]
        } else if browsing {
            vec![footer_button(
                BROWSER_CANCEL,
                "Cancel import",
                ButtonVariant::Secondary,
            )]
        } else {
            vec![revert, save]
        };
        let logo = if self.logo_theme == Theme::Light {
            self.logo_light.as_ref().or(self.logo_dark.as_ref())
        } else {
            self.logo_dark.as_ref().or(self.logo_light.as_ref())
        };
        let mut header = Vec::with_capacity(2);
        if let Some(logo) = logo.cloned() {
            header.push(
                Element::new(
                    BRAND_LOGO,
                    Widget::Image(
                        logo,
                        ImageStyle {
                            fit: ImageFit::Contain,
                            ..Default::default()
                        },
                    ),
                )
                .layout(Layout::new().width(Length::Px(24.)).height(Length::Px(24.))),
            );
        }
        header.push(Element::heading(903, "Knave Settings", HeadingLevel::H3));
        let sidebar = Element::sidebar(
            941,
            vec![
                Element::new(942, Widget::Panel)
                    .without_surface()
                    .layout(
                        Layout::new()
                            .flow(Flow::Row)
                            .align(Align::Center)
                            .with_margin(Insets {
                                bottom: 6.,
                                ..Default::default()
                            }),
                    )
                    .children(header),
                Element::new(FILTER, Widget::TextInput(filter)),
                Element::new(902, Widget::Scroll)
                    .layout(Layout::new().height(Length::Fill).gap(4.))
                    .children(navigation),
            ],
        )
        .layout(
            Layout::new()
                .width(Length::Px(210.))
                .height(Length::Fill)
                .padding(10.)
                .gap(4.),
        );
        let mut body = vec![
            Element::new(944, Widget::Panel)
                .layout(Layout::new().gap(3.))
                .children(vec![
                    text(945, section(self.page)).class("muted"),
                    Element::heading(905, heading, HeadingLevel::H1),
                ]),
        ];
        body.extend(content);
        let column = Element::new(904, Widget::Panel)
            .layout(Layout::new().max_width(818.).gap(15.))
            .children(body);
        let workspace = Element::new(scroll, Widget::Scroll)
            .layout(
                Layout::new()
                    .height(Length::Fill)
                    .padding(30.)
                    .align(Align::Center),
            )
            .children(vec![column]);
        let status = if dirty && self.status.is_empty() {
            "Unsaved changes"
        } else {
            &self.status
        };
        let footer = Element::new(906, Widget::Panel)
            .class("settings-footer")
            .layout(
                Layout::new()
                    .flow(Flow::Row)
                    .padding(10.)
                    .align(Align::Center),
            )
            .children(
                std::iter::once(text(STATUS, status).class("muted"))
                    .chain(footer_buttons)
                    .collect(),
            );
        let mut root = Element::new(900, Widget::Panel)
            .layout(Layout::new().flow(Flow::Row).height(Length::Fill).gap(0.))
            .children(vec![
                sidebar,
                Element::new(901, Widget::Panel)
                    .layout(Layout::new().height(Length::Fill).gap(0.))
                    .children(vec![workspace, footer]),
            ]);
        // Keep the caret and selection when an edit refreshes dependent controls.
        if let Some(id) = self.scene.focus()
            && let Some(Widget::TextInput(edit)) = self.scene.widget(id)
        {
            preserve_selection(&mut root, id, edit);
        }
        self.scene.replace(root)?;
        Ok(())
    }

    fn remap_list_state(&mut self, list: &[forms::Part], index: impl Fn(usize) -> Option<usize>) {
        let remap = |mut path: Path| {
            if path.starts_with(list)
                && let Some(forms::Part::Index(current)) = path.get_mut(list.len())
            {
                *current = index(*current)?;
            }
            Some(path)
        };
        self.edits = self
            .edits
            .drain()
            .filter_map(|(path, value)| Some((remap(path)?, value)))
            .collect();
        self.expanded = self.expanded.drain().filter_map(remap).collect();
    }

    fn add_list_item(&mut self, list: Path, value: Value) {
        let index =
            if let Some(items) = get_mut(&mut self.draft, &list).and_then(Value::as_array_mut) {
                items.push(value);
                items.len() - 1
            } else {
                set(&mut self.draft, &list, Some(Value::Array(vec![value])));
                0
            };
        let mut item = list;
        item.push(forms::Part::Index(index));
        self.expanded.insert(item);
    }

    fn form_action(&mut self, action: Action, op: Op) -> config::Result<bool> {
        self.status.clear();
        match (action, op) {
            (
                Action::TextChanged(_, text) | Action::Cut { text, .. },
                Op::Edit(path, kind, optional),
            ) => {
                self.edits.insert(
                    path,
                    Edit {
                        text,
                        kind,
                        optional,
                    },
                );
                return Ok(true);
            }
            (Action::Toggled(_, checked), Op::Toggle(path)) => {
                set(&mut self.draft, &path, Some(Value::Boolean(checked)))
            }
            (Action::Toggled(_, checked), Op::ToggleTable(path, default_table)) => {
                if checked {
                    set(&mut self.draft, &path, Some(default_table));
                    self.expanded.insert(path);
                } else {
                    self.edits.retain(|key, _| !key.starts_with(&path));
                    self.expanded.retain(|key| !key.starts_with(&path));
                    set(&mut self.draft, &path, None);
                }
            }
            (Action::Selected(_, choice), Op::Preset(field, values)) => {
                if let Some(value) = values.get(choice as usize) {
                    self.expanded.remove(&field);
                    self.edits.remove(&field);
                    set(&mut self.draft, &field, Some(value.clone()));
                } else {
                    self.expanded.insert(field);
                }
            }
            (Action::ValueCommitted(_, value), Op::Temperature) => {
                set(
                    &mut self.draft,
                    &path("quick_settings.night_light.temperature"),
                    Some(Value::Integer(value.round() as i64)),
                );
            }
            (Action::Selected(_, choice), Op::Swipe(direction, action)) => {
                self.flush_edits()?;
                let bindings = get_mut(&mut self.draft, &path("compositor.gesture.bind"))
                    .and_then(Value::as_array_mut)
                    .ok_or("Missing gesture bindings")?;
                let next = Value::String(if choice == 0 { action } else { "none" }.into());
                if let Some(binding) = bindings
                    .iter_mut()
                    .rev()
                    .find(|b| forms::swipe_matches(b, direction))
                {
                    binding["action"] = next;
                } else if choice != 0 {
                    bindings.push(Value::Table(toml::Table::from_iter([
                        ("fingers".into(), Value::Integer(3)),
                        ("direction".into(), direction.into()),
                        ("action".into(), next),
                    ])));
                }
            }
            (Action::Toggled(_, checked), Op::Indicator(name)) => {
                let items = get_mut(&mut self.draft, &path("shell.bar.system.items"))
                    .and_then(Value::as_array_mut)
                    .ok_or("Missing indicators")?;
                items.retain(|v| v.as_str() != Some(&name));
                if checked {
                    items.push(Value::String(name));
                }
            }
            (Action::Drop { payload, .. }, Op::BarDrop(group, index)) => {
                self.drop_bar_module(payload, &group, index)?
            }
            (Action::Drop { payload, .. }, Op::PickModule(target)) => {
                if let Some(key) = forms::BAR_GROUPS.get((target / 1_000_000) as usize) {
                    self.drop_bar_module(payload, key, (target % 1_000_000 - 1) as usize)?;
                } else {
                    self.drop_bar_module(payload, "palette", 0)?;
                }
            }
            (Action::Activated(_), Op::PickModule(payload)) => {
                self.module_pick = (self.module_pick != Some(payload)).then_some(payload);
            }
            (Action::Selected(_, index), Op::Choose(path, options)) => {
                if let Some(value) = options.get(index as usize) {
                    if forms::dispatch_changes_arguments(&self.draft, &path, value.as_ref()) {
                        self.flush_edits()?;
                    }
                    self.edits.remove(&path);
                    forms::select(&mut self.draft, &path, value.clone());
                    self.preview = None;
                }
            }
            (Action::Activated(_), Op::Expand(path)) => {
                if !self.expanded.remove(&path) {
                    self.expanded.insert(path);
                }
            }
            (Action::Activated(_), Op::Pick(list, replace)) => {
                self.catalog = knave_apps::Catalog::load()?;
                self.picker = Some(apps::Picker {
                    list,
                    query: String::new(),
                    replace,
                });
            }
            (Action::Activated(_), Op::ConfigureDisplay(name, existing)) => {
                let rules = path("compositor.output.display");
                self.display_tab = 1;
                if let Some(index) = existing {
                    let mut item = rules;
                    item.push(forms::Part::Index(index));
                    self.expanded.insert(item);
                } else {
                    let entry =
                        Value::Table(toml::Table::from_iter([("name".into(), name.into())]));
                    self.add_list_item(rules, entry);
                }
            }
            (Action::Selected(_, index), Op::AddDevice(devices)) => {
                if let Some(name) = devices.get(index as usize) {
                    self.add_list_item(
                        path("compositor.device"),
                        Value::Table(toml::Table::from_iter([(
                            "name".into(),
                            name.clone().into(),
                        )])),
                    );
                }
            }
            (Action::Activated(_), Op::Undo(path)) => {
                let value = get(&self.baseline, &path).cloned();
                set(&mut self.draft, &path, value);
                self.edits.retain(|key, _| !key.starts_with(&path));
                self.expanded.retain(|key| !key.starts_with(&path));
            }
            (Action::Activated(_), Op::Add(path, value)) => self.add_list_item(path, value),
            (Action::Activated(_), Op::Remove(path)) => {
                let empty_parent =
                    if let Some((forms::Part::Index(removed), list)) = path.split_last() {
                        let list = list.to_vec();
                        self.remap_list_state(&list, |index| match index.cmp(removed) {
                            std::cmp::Ordering::Equal => None,
                            std::cmp::Ordering::Greater => Some(index - 1),
                            std::cmp::Ordering::Less => Some(index),
                        });
                        Some(list)
                    } else {
                        self.edits.retain(|key, _| !key.starts_with(&path));
                        self.expanded.retain(|key| !key.starts_with(&path));
                        None
                    };
                set(&mut self.draft, &path, None);
                if let Some(list) = empty_parent
                    && forms::is_optional_list(&list)
                    && get(&self.draft, &list)
                        .and_then(Value::as_array)
                        .is_some_and(Vec::is_empty)
                {
                    set(&mut self.draft, &list, None);
                }
            }
            (Action::Activated(_), Op::Move(path, from, to)) => {
                if let Some(items) = get_mut(&mut self.draft, &path).and_then(Value::as_array_mut) {
                    items.swap(from, to);
                    self.remap_list_state(&path, |i| {
                        Some(if i == from {
                            to
                        } else if i == to {
                            from
                        } else {
                            i
                        })
                    });
                }
            }
            (
                Action::TextChanged(_, text) | Action::Cut { text, .. },
                op @ (Op::EnvName(index) | Op::EnvValue(index)),
            ) => {
                if let Ok(environment) = &mut self.environment
                    && let Some(variable) = environment.variables.get_mut(index)
                {
                    if matches!(op, Op::EnvName(_)) {
                        variable.name = text;
                    } else {
                        variable.value = text;
                    }
                }
                return Ok(true);
            }
            (Action::Activated(_), Op::EnvAdd) => {
                if let Ok(environment) = &mut self.environment {
                    environment.variables.push(Default::default());
                }
            }
            (Action::Activated(_), Op::EnvRemove(index)) => {
                if let Ok(environment) = &mut self.environment
                    && index < environment.variables.len()
                {
                    environment.variables.remove(index);
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn drop_bar_module(
        &mut self,
        payload: u64,
        target_group: &str,
        target_index: usize,
    ) -> config::Result<()> {
        self.module_pick = None;
        let source_group = (payload / 1_000_000) as usize;
        let source_index = (payload % 1_000_000).saturating_sub(1) as usize;
        if target_group == "palette" {
            if let Some(source_key) = forms::BAR_GROUPS.get(source_group) {
                let items = get_mut(&mut self.draft, &path(source_key))
                    .and_then(Value::as_array_mut)
                    .ok_or("Missing status bar section")?;
                if source_index < items.len() {
                    items.remove(source_index);
                }
            }
            return Ok(());
        }
        if source_group == 3 {
            let Some(&module) = forms::MODULES.get(source_index) else {
                return Ok(());
            };
            if let Some(existing) = forms::module_source(&self.draft, module) {
                return self.drop_bar_module(existing, target_group, target_index);
            }
            let value = Value::String(module.into());
            if !forms::BAR_GROUPS.contains(&target_group) {
                return Ok(());
            }
            let items = get_mut(&mut self.draft, &path(target_group))
                .and_then(Value::as_array_mut)
                .ok_or("Missing status bar section")?;
            items.insert(target_index.min(items.len()), value);
            return Ok(());
        }
        let Some(source_key) = forms::BAR_GROUPS.get(source_group) else {
            return Ok(());
        };
        if !forms::BAR_GROUPS.contains(&target_group) {
            return Ok(());
        }
        let source_path = path(source_key);
        let Some(source_items) =
            get_mut(&mut self.draft, &source_path).and_then(Value::as_array_mut)
        else {
            return Ok(());
        };
        if source_index >= source_items.len() {
            return Ok(());
        }
        let value = source_items.remove(source_index);
        let target_path = path(target_group);
        let target_items = get_mut(&mut self.draft, &target_path)
            .and_then(Value::as_array_mut)
            .ok_or("Missing status bar section")?;
        let index = if *source_key == target_group && source_index < target_index {
            target_index.saturating_sub(1)
        } else {
            target_index
        }
        .min(target_items.len());
        target_items.insert(index, value);
        Ok(())
    }

    fn environment_view(&mut self) -> config::Result<Vec<Element>> {
        let environment = match &self.environment {
            Ok(environment) => environment,
            Err(error) => {
                return Ok(vec![text(
                    50,
                    format!(
                        "Could not read the environment file. {error} Fix it, then choose Revert."
                    ),
                )]);
            }
        };
        let key = path("environment");
        let add = forms::id(&key, "add");
        self.actions.insert(ElementId(add), Op::EnvAdd);
        let mut rows = vec![
            Element::new(51, Widget::Panel)
                .class("settings-row")
                .layout(Layout::new().flow(Flow::Row).align(Align::Center))
                .children(vec![
                    Element::heading(52, "Session variables", HeadingLevel::H2),
                    footer_button(add, "Add variable", ButtonVariant::Secondary),
                ]),
            text(53, format!("Saved in {}", environment.path.display())),
        ];
        if environment.variables.is_empty() {
            rows.push(text(54, "No variables yet."));
        }
        for (index, variable) in environment.variables.iter().enumerate() {
            let mut item = key.clone();
            item.push(forms::Part::Index(index));
            let name = forms::id(&item, "name");
            let value = forms::id(&item, "value");
            let remove = forms::id(&item, "remove");
            self.actions.insert(ElementId(name), Op::EnvName(index));
            self.actions.insert(ElementId(value), Op::EnvValue(index));
            self.actions.insert(ElementId(remove), Op::EnvRemove(index));
            rows.push(
                Element::new(forms::id(&item, "row"), Widget::Panel)
                    .class("app-row")
                    .layout(Layout::new().flow(Flow::Row).align(Align::Center))
                    .children(vec![
                        input(name, &variable.name)?.layout(Layout::new().width(Length::Px(220.0))),
                        text(forms::id(&item, "equals"), "="),
                        input(value, &variable.value)?,
                        small_button(remove, "Remove", ButtonVariant::Ghost),
                    ]),
            );
        }
        Ok(vec![
            Element::new(55, Widget::Panel)
                .class("settings-group")
                .children(rows),
        ])
    }

    fn event(&mut self, action: Action, id: ElementId) -> config::Result<bool> {
        if self.loaded
            && PAGES[self.page].title == "Windows"
            && self.window_tab == TILING_TAB
            && layout::action(
                &action,
                &mut self.draft,
                &self.layout_defaults,
                &mut self.layout_size_preview,
            )?
        {
            self.status.clear();
            return Ok(true);
        }
        if let Some(op) = self.actions.get(&id).cloned() {
            return self.form_action(action, op);
        }
        match action {
            Action::TextChanged(_, text) | Action::Cut { text, .. } if id.0 == FILTER => {
                self.filter = text;
                return Ok(true);
            }
            Action::Toggled(_, _) if id.0 == NIGHT_SCHEDULE => {}
            Action::TextChanged(_, text) | Action::Cut { text, .. } if id.0 == apps::SEARCH => {
                if let Some(picker) = &mut self.picker {
                    picker.query = text;
                }
                return Ok(true);
            }
            Action::TextChanged(_, text) | Action::Cut { text, .. } if id.0 == BROWSER_INPUT => {
                if let Some(browser) = &mut self.browser {
                    browser.input = text;
                }
                return Ok(false);
            }
            Action::TextChanged(_, text) | Action::Cut { text, .. } if id.0 == POLICY_INPUT => {
                self.app_id = text;
                return Ok(false);
            }
            Action::Activated(_) | Action::Submitted(_, _) => {}
            _ => return Ok(false),
        }
        self.status.clear();
        match id.0 {
            SAVE => {
                if PAGES[self.page].title == "Review changes" {
                    self.status = self.save()?;
                } else {
                    self.flush_edits()?;
                    self.module_pick = None;
                    self.page = PAGES
                        .iter()
                        .position(|page| page.title == "Review changes")
                        .unwrap();
                }
            }
            OPEN_APPEARANCE => self.page = 0,
            UNDO_IMPORT => self.import = None,
            UNDO_ENV => {
                if let Ok(env) = &mut self.environment {
                    env.revert()
                }
            }
            n if (MOVE_MODULE..=MOVE_MODULE + 6).contains(&n) => {
                if let Some(payload) = self.module_pick.take() {
                    let index = (payload % 1_000_000 - 1) as usize;
                    let key = forms::BAR_GROUPS.get((payload / 1_000_000) as usize);
                    match n - MOVE_MODULE {
                        section @ 0..=2 => self.drop_bar_module(
                            payload,
                            forms::BAR_GROUPS[section as usize],
                            usize::MAX,
                        )?,
                        3 | 4 => {
                            if let Some(key) = key {
                                self.drop_bar_module(
                                    payload,
                                    key,
                                    if n == MOVE_MODULE + 3 {
                                        index.saturating_sub(1)
                                    } else {
                                        index + 2
                                    },
                                )?;
                            }
                        }
                        5 => self.drop_bar_module(payload, "palette", 0)?,
                        _ => {}
                    }
                }
            }
            REVERT => self.load(),
            BROWSE => {
                self.browser = Some(wallpaper::Browser::open(
                    wallpaper::Browser::initial_directory(),
                )?)
            }
            DEFAULT_WALLPAPER => {
                self.import = None;
                self.preview = None;
                set(&mut self.draft, &path("shell.wallpaper.image"), None);
            }
            BROWSER_OPEN | BROWSER_INPUT => {
                if let Some(browser) = &self.browser {
                    self.open_path(browser.entered_path())?;
                }
            }
            BROWSER_UP => {
                if let Some(parent) = self
                    .browser
                    .as_ref()
                    .and_then(|browser| browser.directory.parent())
                {
                    self.open_path(parent.to_owned())?;
                }
            }
            BROWSER_CANCEL => self.browser = None,
            POLICY_INPUT | POLICY_ADD => {
                let app_id = self.app_id.trim();
                if app_id.is_empty() {
                    return Err("Enter an application ID.".into());
                }
                let mut policy = path("notifications.app");
                policy.push(forms::Part::Key(app_id.into()));
                if get(&self.draft, &policy).is_some() {
                    return Err("This application already has a policy.".into());
                }
                set(
                    &mut self.draft,
                    &policy,
                    Some(Value::try_from(
                        knave_config::notifications::AppPolicy::default(),
                    )?),
                );
                self.expanded.insert(policy);
                self.app_id.clear();
            }
            apps::CANCEL => self.picker = None,
            SESSION_OPTIONS => self.session_options = !self.session_options,
            REFRESH_DISPLAYS => self.displays = displays::connected(),
            OPEN_DISPLAY_RULES => {
                self.page = PAGES
                    .iter()
                    .position(|page| page.title == "Display")
                    .unwrap();
                self.display_tab = 1;
                self.displays = displays::connected();
            }
            number if (DISPLAY_TAB..DISPLAY_TAB + DISPLAY_TABS.len() as u64).contains(&number) => {
                self.display_tab = (number - DISPLAY_TAB) as usize;
            }
            number if (WINDOW_TAB..WINDOW_TAB + WINDOW_TABS.len() as u64).contains(&number) => {
                self.window_tab = (number - WINDOW_TAB) as usize;
            }
            number if (BAR_TAB..BAR_TAB + BAR_TABS.len() as u64).contains(&number) => {
                self.module_pick = None;
                self.system_preview = false;
                self.bar_tab = (number - BAR_TAB) as usize;
            }
            SYSTEM_PREVIEW => self.system_preview = !self.system_preview,
            NIGHT_SCHEDULE => {
                self.flush_edits()?;
                let start = path("quick_settings.night_light.start");
                let end = path("quick_settings.night_light.end");
                let enable = get(&self.draft, &start).is_none() && get(&self.draft, &end).is_none();
                set(
                    &mut self.draft,
                    &start,
                    enable.then_some(Value::Integer(1200)),
                );
                set(&mut self.draft, &end, enable.then_some(Value::Integer(420)));
            }
            number if (INPUT_TAB..INPUT_TAB + 2).contains(&number) => {
                self.input_tab = (number - INPUT_TAB) as usize;
                if self.input_tab == 1 {
                    self.device_names();
                }
            }
            number if (RULE_TAB..RULE_TAB + RULE_TABS.len() as u64).contains(&number) => {
                self.rule_tab = (number - RULE_TAB) as usize;
            }
            number if number >= apps::PICK_ENTRY => {
                if let Some(picker) = self.picker.take()
                    && let Some(app) = self.catalog.get((number - apps::PICK_ENTRY) as usize)
                {
                    if let Some(target) = picker.replace {
                        let entry = picker.list.entry(app);
                        set(&mut self.draft, &target, entry.get("app_id").cloned());
                        self.edits.remove(&target);
                        return Ok(true);
                    }
                    let mut path = path(picker.list.key());
                    if let Some(items) =
                        get_mut(&mut self.draft, &path).and_then(Value::as_array_mut)
                    {
                        path.push(forms::Part::Index(items.len()));
                        items.push(picker.list.entry(app));
                        self.expanded.insert(path);
                    }
                }
            }
            number if (NAV..NAV + PAGES.len() as u64).contains(&number) => {
                let destination = (number - NAV) as usize;
                if PAGES[destination].title == "Review changes" {
                    self.flush_edits()?;
                }
                self.module_pick = None;
                self.system_preview = false;
                self.page = destination;
                self.browser = None;
                self.picker = None;
                if PAGES[self.page].title == "Input & devices" {
                    self.device_names();
                }
                if PAGES[self.page].title == "Display" {
                    self.displays = displays::connected();
                }
            }
            number if number >= BROWSER_ENTRY => {
                if let Some(entry) = self
                    .browser
                    .as_ref()
                    .and_then(|browser| browser.entries.get((number - BROWSER_ENTRY) as usize))
                {
                    self.open_path(entry.clone())?;
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

impl Application for Settings {
    fn app_id(&self) -> Option<&str> {
        Some("de.knave.Settings")
    }

    fn scene(&mut self) -> &mut Scene {
        &mut self.scene
    }

    fn theme_changed(&mut self, theme: Theme) -> AppResult {
        if self.logo_theme != theme {
            self.logo_theme = theme;
            self.render()?;
        }
        Ok(())
    }

    fn resized(&mut self, ctx: &mut AppContext<'_>) -> AppResult {
        let width = (ctx.inner_size()[0] - 270.).clamp(1., 818.);
        if width != self.column_width {
            self.column_width = width;
            self.render()?;
        }
        Ok(())
    }

    fn action(&mut self, action: Action, _ctx: &mut AppContext<'_>) -> AppResult {
        let id = match &action {
            Action::Activated(id)
            | Action::TextChanged(id, _)
            | Action::Toggled(id, _)
            | Action::ValueChanged(id, _)
            | Action::ValueCommitted(id, _)
            | Action::Cancelled(id)
            | Action::Selected(id, _)
            | Action::Submitted(id, _)
            | Action::Cut { id, .. } => *id,
            Action::Drop {
                target: Some(id), ..
            } => *id,
            _ => return Ok(()),
        };
        match self.event(action, id) {
            Ok(true) => self.render(),
            Ok(false) => Ok(()),
            Err(error) => {
                self.status = error.to_string();
                self.render()
            }
        }
    }
}

fn preserve_selection(element: &mut Element, id: ElementId, edit: &TextEdit) {
    if element.id == id
        && let Widget::TextInput(next) = &mut element.widget
        && next.text() == edit.text()
    {
        next.clone_from(edit);
        return;
    }
    for child in &mut element.children {
        preserve_selection(child, id, edit);
    }
}

fn load_logo(light: bool) -> Option<UiImage> {
    let svg = if light { LOGO_LIGHT_SVG } else { LOGO_DARK_SVG };
    UiImage::from_svg(svg, 48, 48)
}

fn text(id: u64, caption: impl Into<String>) -> Element {
    Element::new(id, Widget::Text(caption.into()))
}

fn review_row(id: u64, label: &str, detail: &str, undo: u64) -> Element {
    Element::new(id, Widget::Panel)
        .class("settings-row")
        .layout(Layout::new().flow(Flow::Row).align(Align::Center))
        .children(vec![
            Element::new(id + 1, Widget::Panel)
                .class("plain")
                .layout(Layout::new().gap(3.))
                .children(vec![
                    text(id + 2, label),
                    text(id + 3, detail).class("muted"),
                ]),
            small_button(undo, "Undo", ButtonVariant::Secondary),
        ])
}

fn section(page: usize) -> &'static str {
    match page {
        0..=5 => "Desktop",
        6..=9 => "Input",
        _ => "System",
    }
}

fn card(id: u64, name: &str, rows: Vec<Element>) -> Element {
    Element::new(id, Widget::Panel)
        .class("settings-group")
        .children(
            std::iter::once(Element::heading(id + 1, name, HeadingLevel::H2))
                .chain(rows)
                .collect(),
        )
}

fn tabs(id: u64, base: u64, tabs: &[(&str, &[&str])], selected: usize) -> Element {
    Element::new(id, Widget::Panel)
        .class("tabs")
        .layout(Layout::new().flow(Flow::Row).gap(17.))
        .children(
            tabs.iter()
                .enumerate()
                .map(|(index, (label, _))| {
                    Element::new(
                        base + index as u64,
                        Widget::Selectable {
                            label: (*label).into(),
                            selected: index == selected,
                        },
                    )
                    .layout(Layout::new().width(Length::Px(label.len() as f32 * 7.7 + 10.)))
                })
                .collect(),
        )
}

fn small_button(id: u64, label: &str, variant: ButtonVariant) -> Element {
    Element::action_button(id, label, variant)
        .layout(Layout::new().width(Length::Auto).min_width(92.0))
}

fn footer_button(id: u64, label: &str, variant: ButtonVariant) -> Element {
    Element::action_button(id, label, variant)
        .layout(Layout::new().width(Length::Auto).min_width(148.0))
}

fn input(id: u64, value: &str) -> Result<Element, UiError> {
    Ok(Element::new(id, Widget::TextInput(TextEdit::new(value)?)).class("settings-input"))
}

fn changed_values(before: &Value, after: &Value, path: Path) -> Vec<(Path, String, String)> {
    if before == after {
        return Vec::new();
    }
    if let (Some(before), Some(after)) = (before.as_table(), after.as_table()) {
        let keys: std::collections::BTreeSet<_> = before.keys().chain(after.keys()).collect();
        return keys
            .into_iter()
            .flat_map(|key| {
                let mut path = path.clone();
                path.push(forms::Part::Key(key.clone()));
                match (before.get(key), after.get(key)) {
                    (Some(old), Some(new)) => changed_values(old, new, path),
                    (Some(old), None) => vec![(path, old.to_string(), "Not set".into())],
                    (None, Some(new)) => vec![(path, "Not set".into(), new.to_string())],
                    (None, None) => Vec::new(),
                }
            })
            .collect();
    }
    vec![(path, before.to_string(), after.to_string())]
}

fn validate_shortcut_conflicts(baseline: &Value, draft: &Value) -> config::Result<()> {
    let before = get(baseline, &path("compositor.bind"));
    let after = get(draft, &path("compositor.bind"));
    let old_mod = get(baseline, &path("compositor.modkey"))
        .and_then(Value::as_str)
        .unwrap_or("Super");
    let modifier = get(draft, &path("compositor.modkey"))
        .and_then(Value::as_str)
        .unwrap_or("Super");
    if before == after && old_mod == modifier {
        return Ok(());
    }
    let mut seen = HashSet::new();
    if let Some(bindings) = after.and_then(Value::as_array) {
        for binding in bindings {
            let Some(keys) = binding.get("keys").and_then(Value::as_str) else {
                continue;
            };
            let resolved = keys
                .split('+')
                .map(|key| {
                    if key.eq_ignore_ascii_case("MOD") {
                        modifier.to_ascii_uppercase()
                    } else {
                        key.trim().to_ascii_uppercase()
                    }
                })
                .collect::<Vec<_>>();
            let mut resolved = resolved;
            resolved.sort();
            let chord = resolved.join("+");
            if !seen.insert(chord.clone()) {
                return Err(format!("Shortcut conflict: {keys} resolves to the same key combination as another binding.").into());
            }
        }
    }
    Ok(())
}

fn browser_view(browser: &wallpaper::Browser) -> config::Result<Vec<Element>> {
    let mut entries = vec![
        text(40, "Choose a PNG or JPEG, or enter its path."),
        Element::new(41, Widget::Panel)
            .layout(Layout::new().flow(Flow::Row))
            .children(vec![
                input(BROWSER_INPUT, &browser.input)?,
                Element::action_button(BROWSER_OPEN, "Open", ButtonVariant::Primary),
            ]),
        Element::action_button(BROWSER_UP, "Parent folder", ButtonVariant::Ghost),
    ];
    if browser.entries.is_empty() {
        entries.push(text(42, "No folders or supported images here."));
    }
    entries.extend(browser.entries.iter().enumerate().map(|(index, path)| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let caption = if path.is_dir() {
            format!("{name}/")
        } else {
            name.into_owned()
        };
        Element::new(
            BROWSER_ENTRY + index as u64,
            Widget::Selectable {
                label: caption,
                selected: false,
            },
        )
    }));
    Ok(entries)
}

struct DesktopTheme(PathBuf);

impl DesktopTheme {
    fn selected(&self) -> (ThemePolicy, Option<PathBuf>) {
        let document = ConfigDocument::load_session_path(&self.0).ok();
        let appearance = document
            .as_ref()
            .map(|d| d.config().appearance.clone())
            .unwrap_or_default();
        let theme = if appearance.effective_theme().is_light() {
            Theme::Light
        } else {
            Theme::Dark
        };
        let contrast = if appearance.high_contrast() {
            Contrast::High
        } else {
            Contrast::Standard
        };
        let chroma = match appearance.chroma {
            knave_config::ChromaPreference::FullColor => Chroma::FullColor,
            knave_config::ChromaPreference::Monochrome => Chroma::Monochrome,
        };
        let stylesheet = theme_file::data_home()
            .ok()
            .and_then(|home| theme_file::theme_css_path(home, &appearance.theme_name, theme).ok());
        (ThemePolicy::new(theme, contrast, chroma), stylesheet)
    }
}

impl ThemeProvider for DesktopTheme {
    fn load(&self) -> Result<ThemeSelection, String> {
        let (policy, stylesheet) = self.selected();
        let stylesheet = stylesheet
            .map(theme_file::load_css)
            .transpose()
            .map_err(|error| error.to_string())?
            .flatten()
            .unwrap_or_default();
        Ok(ThemeSelection::new(policy, stylesheet))
    }

    fn watch_paths(&self) -> Vec<PathBuf> {
        let (_, stylesheet) = self.selected();
        std::iter::once(self.0.clone())
            .chain(ConfigDocument::system_paths())
            .chain(stylesheet)
            .collect()
    }
}

const DISPLAY_VERSION: &str = env!("KNAVE_DISPLAY_VERSION");

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CliAction {
    Run,
    PrintVersion,
    PrintHelp,
}

fn parse_args(args: &[String]) -> Result<CliAction, String> {
    match args {
        [] => Ok(CliAction::Run),
        [flag] if flag == "-V" || flag == "--version" => Ok(CliAction::PrintVersion),
        [flag] if flag == "-h" || flag == "--help" => Ok(CliAction::PrintHelp),
        [other, ..] => Err(format!("unknown argument: {other}")),
    }
}

fn main() -> AppResult {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse_args(&args)? {
        CliAction::PrintVersion => {
            println!("knave-settings {DISPLAY_VERSION}");
            return Ok(());
        }
        CliAction::PrintHelp => {
            println!("usage: knave-settings [--version] [--help]");
            return Ok(());
        }
        CliAction::Run => {}
    }
    let file = ConfigDocument::default_path()?;
    knave_app::run_with_theme_provider(
        "Knave Settings",
        [1040.0, 760.0],
        Settings::new(file.clone())?,
        Arc::new(DesktopTheme(file)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_uses_bundled_knave_logo_and_follows_theme() -> AppResult {
        for light in [false, true] {
            let logo = load_logo(light).expect("bundled Knave logo SVG must rasterize");
            assert_eq!((logo.width(), logo.height()), (48, 48));
            assert!(logo.pixels().as_chunks::<4>().0.iter().any(|px| px[3] > 0));
        }
        let dir = tempfile::tempdir()?;
        let mut app = Settings::new(dir.path().join("config.toml"))?;
        let dark_pixels = match app.scene.widget(ElementId(BRAND_LOGO)) {
            Some(Widget::Image(image, _)) => image.pixels().to_vec(),
            other => panic!("expected sidebar logo image, got {other:?}"),
        };
        app.theme_changed(Theme::Light)?;
        let light_pixels = match app.scene.widget(ElementId(BRAND_LOGO)) {
            Some(Widget::Image(image, _)) => image.pixels().to_vec(),
            other => panic!("expected sidebar logo image, got {other:?}"),
        };
        assert_ne!(dark_pixels, light_pixels);
        Ok(())
    }

    #[test]
    fn sidebar_uses_unified_native_component_defaults() -> AppResult {
        use knave_ui::DisplayCommand;
        use knave_ui::toolkit::{Key, KeyModifiers};
        struct Metrics;
        impl TextMeasurer for Metrics {
            fn measure(
                &mut self,
                text: &str,
                style: &knave_ui::TextStyle,
                width: f32,
            ) -> TextLayout {
                TextLayout {
                    size: [
                        (text.chars().count() as f32 * 8.0).min(width),
                        style.line_height,
                    ],
                    carets: vec![],
                }
            }
            fn measure_spans(
                &mut self,
                spans: &[knave_ui::TextSpan],
                style: &knave_ui::TextStyle,
                width: f32,
            ) -> TextLayout {
                let text: String = spans.iter().map(|s| s.text.as_str()).collect();
                self.measure(&text, style, width)
            }
        }
        let dir = tempfile::tempdir()?;
        let mut app = Settings::new(dir.path().join("config.toml"))?;
        app.scene.layout([1200., 800.], &mut Metrics);
        let first = app.scene.bounds(ElementId(NAV)).unwrap();
        let second = app.scene.bounds(ElementId(NAV + 1)).unwrap();
        assert_eq!(first.height, 36.0);
        assert_eq!(second.height, 36.0);
        assert_eq!(second.y - (first.y + first.height), 4.0);
        let surface = app.scene.theme_color("--surface").unwrap();
        let selected = app.scene.theme_color("--surface-selected").unwrap();
        let muted = app.scene.theme_color("--text-secondary").unwrap();
        let accent = app.scene.theme_color("--accent").unwrap();
        let rest_style = app.scene.computed_style(ElementId(NAV + 1)).unwrap();
        assert_eq!(
            rest_style.style.background.and_then(|p| p.fill),
            Some(surface)
        );
        assert_eq!(rest_style.style.radius, 2.0);
        let active_style = app.scene.computed_style(ElementId(NAV)).unwrap();
        assert_eq!(
            active_style.style.background.and_then(|p| p.fill),
            Some(selected)
        );
        assert_eq!(active_style.style.radius, 7.0);
        // Keyboard focus on the active row applies the muted border with no outline.
        app.scene.set_focus(Some(ElementId(NAV)))?;
        app.scene.event(knave_ui::toolkit::Input::Key {
            key: Key::Tab,
            modifiers: KeyModifiers::default(),
            pressed: true,
            repeat: false,
        });
        app.scene.set_focus(Some(ElementId(NAV)))?;
        let focused = app.scene.computed_style(ElementId(NAV)).unwrap();
        assert_eq!(focused.borders.top.color, muted);
        assert_eq!(focused.borders.left.color, muted);
        assert!(focused.outline.is_none_or(|o| o.width == 0.0));
        let list = app.scene.display_list([1200., 800.], &mut Metrics);
        assert!(list.commands.iter().any(|cmd| matches!(
            cmd,
            DisplayCommand::Shape { bounds, paint, .. }
                if bounds.y == first.y + 1.0
                    && paint.edge_borders.is_some_and(|e| e.left.width == 3.0 && e.left.color == accent)
        )));
        Ok(())
    }

    #[test]
    fn review_step_flushes_edits_and_shortcut_conflicts_are_rejected() -> AppResult {
        let dir = tempfile::tempdir()?;
        let mut app = Settings::new(dir.path().join("config.toml"))?;
        app.page = PAGES
            .iter()
            .position(|page| page.title == "Keyboard")
            .unwrap();
        let delay = path("compositor.keyboard.repeat_delay_ms");
        app.edits.insert(
            delay.clone(),
            Edit {
                text: "700".into(),
                kind: forms::FieldKind::Value(Value::Integer(0)),
                optional: false,
            },
        );
        let mut ctx = AppContext::headless([1040.0, 760.0], 1.0);
        app.action(Action::Activated(ElementId(SAVE)), &mut ctx)?;
        assert_eq!(PAGES[app.page].title, "Review changes");
        assert_eq!(
            get(&app.draft, &delay).and_then(Value::as_integer),
            Some(700)
        );
        assert!(!app.review_view().is_empty());

        let mut draft = app.draft.clone();
        set(
            &mut draft,
            &path("compositor.bind"),
            Some(Value::Array(vec![
                Value::Table(toml::from_str("keys='MOD+Q'\ndispatch='reload'").unwrap()),
                Value::Table(toml::from_str("keys='Super+Q'\ndispatch='lock'").unwrap()),
            ])),
        );
        assert!(validate_shortcut_conflicts(&app.baseline, &draft).is_err());
        Ok(())
    }

    #[test]
    fn bar_drag_moves_a_module_between_sections() -> AppResult {
        let dir = tempfile::tempdir()?;
        let mut app = Settings::new(dir.path().join("config.toml"))?;
        let left_before = get(&app.draft, &path("shell.bar.left"))
            .and_then(Value::as_array)
            .unwrap()
            .clone();
        let center_before = get(&app.draft, &path("shell.bar.center"))
            .and_then(Value::as_array)
            .unwrap()
            .clone();
        let moved = left_before[0].clone();
        app.drop_bar_module(1, "shell.bar.center", 0)?;
        assert_eq!(
            get(&app.draft, &path("shell.bar.left"))
                .and_then(Value::as_array)
                .unwrap(),
            &left_before[1..]
        );
        assert_eq!(
            get(&app.draft, &path("shell.bar.center"))
                .and_then(Value::as_array)
                .unwrap()[0],
            moved
        );
        assert_eq!(
            get(&app.draft, &path("shell.bar.center"))
                .and_then(Value::as_array)
                .unwrap()
                .len(),
            center_before.len() + 1
        );
        Ok(())
    }

    #[test]
    fn bar_palette_adds_unused_modules_and_dragging_back_removes_them() -> AppResult {
        let dir = tempfile::tempdir()?;
        let mut app = Settings::new(dir.path().join("config.toml"))?;
        app.page = PAGES
            .iter()
            .position(|page| page.title == "Status bar")
            .unwrap();
        app.bar_tab = 1;
        app.render()?;
        let mut ctx = AppContext::headless([1040.0, 760.0], 1.0);

        // The palette copy of Battery is unused and can be dragged to the end of Right.
        let right_list = ElementId(forms::id(&path("shell.bar.right"), "list"));
        app.action(
            Action::Drop {
                source: ElementId(570),
                payload: 3_000_008,
                target: Some(right_list),
                position: [0.0, 0.0],
            },
            &mut ctx,
        )?;
        let right = get(&app.draft, &path("shell.bar.right"))
            .and_then(Value::as_array)
            .unwrap();
        assert_eq!(right.last().and_then(Value::as_str), Some("battery"));

        // Selecting a used palette chip moves its existing instance.
        let battery = ElementId(570);
        assert!(matches!(
            app.scene.widget(battery),
            Some(Widget::Selectable { .. })
        ));
        app.action(Action::Activated(battery), &mut ctx)?;
        app.action(Action::Activated(ElementId(MOVE_MODULE)), &mut ctx)?;
        let payload = forms::module_source(&app.draft, "battery").unwrap();
        assert_eq!(payload / 1_000_000, 0);
        assert!(
            !app.draft["shell"]["bar"]["right"]
                .as_array()
                .unwrap()
                .contains(&Value::from("battery"))
        );

        let palette = ElementId(8_492_001);
        app.action(
            Action::Drop {
                source: ElementId(0),
                payload,
                target: Some(palette),
                position: [0.0, 0.0],
            },
            &mut ctx,
        )?;
        assert!(
            !get(&app.draft, &path("shell.bar.left"))
                .and_then(Value::as_array)
                .unwrap()
                .iter()
                .any(|item| item.as_str() == Some("battery"))
        );

        let mut duplicate = Config::default();
        duplicate
            .shell
            .bar
            .left
            .push(knave_config::bar::BarModule::Clock);
        let error = duplicate.validate().unwrap_err().to_string();
        assert!(error.contains("shell.bar contains duplicate module \"clock\""));
        Ok(())
    }

    #[test]
    fn bar_editor_moves_modules_without_duplicates_and_keeps_indicators_separate() -> AppResult {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("config.toml");
        std::fs::write(&file, "[shell.bar]\nfuture = 'keep'\n")?;
        let mut app = Settings::new(file.clone())?;
        app.page = PAGES.iter().position(|p| p.title == "Status bar").unwrap();
        app.bar_tab = 1;
        app.render()?;
        let mut launcher = path("shell.bar.left");
        launcher.push(forms::Part::Index(0));
        let section = ElementId(forms::id(&launcher, "section"));
        let mut ctx = AppContext::headless([1040.0, 760.0], 1.0);
        for button in [
            section,
            ElementId(MOVE_MODULE + 2),
            ElementId(570),
            ElementId(MOVE_MODULE),
        ] {
            app.action(Action::Activated(button), &mut ctx)?;
        }
        app.bar_tab = 2;
        app.render()?;
        let check = ElementId(forms::id(&path("shell.bar.system.items.battery"), "check"));
        app.action(Action::Toggled(check, true), &mut ctx)?;
        config::save(&file, &app.baseline, &app.draft, |_| Ok(()))?;
        let saved = config::load(&file)?.values;
        let bar = &saved["shell"]["bar"];
        assert_eq!(bar["future"].as_str(), Some("keep"));
        assert_eq!(bar["left"][2].as_str(), Some("battery"));
        assert_eq!(bar["right"][3].as_str(), Some("launcher"));
        assert_eq!(bar["system"]["items"][2].as_str(), Some("battery"));
        Ok(())
    }

    #[test]
    fn screenshot_dropdowns_edit_arguments() -> AppResult {
        let dir = tempfile::tempdir()?;
        let mut app = Settings::new(dir.path().join("config.toml"))?;
        app.page = PAGES.iter().position(|p| p.title == "Shortcuts").unwrap();
        app.render()?;
        let mut ctx = AppContext::headless([1040.0, 760.0], 1.0);
        let mut binding = path("compositor.bind");
        app.action(
            Action::Activated(ElementId(forms::id(&binding, "add"))),
            &mut ctx,
        )?;
        binding.push(forms::Part::Index(0));
        let mut dispatch = binding.clone();
        dispatch.push(forms::Part::Key("dispatch".into()));
        let id = ElementId(forms::id(&dispatch, "control"));
        let Some(Op::Choose(_, choices)) = app.actions.get(&id) else {
            panic!("missing actions")
        };
        let index = choices
            .iter()
            .position(|v| v.as_ref().and_then(Value::as_str) == Some("screenshot"))
            .unwrap();
        app.action(Action::Selected(id, index as _), &mut ctx)?;
        binding.push(forms::Part::Key("args".into()));
        assert_eq!(
            forms::get(&app.draft, &binding),
            Some(&Value::Array(vec!["region".into(), "save".into()]))
        );
        for i in 0..2 {
            let mut arg = binding.clone();
            arg.push(forms::Part::Index(i));
            app.action(
                Action::Selected(ElementId(forms::id(&arg, "control")), 1),
                &mut ctx,
            )?;
        }
        assert_eq!(
            forms::get(&app.draft, &binding),
            Some(&Value::Array(vec!["output".into(), "clipboard".into()]))
        );
        Ok(())
    }

    #[test]
    fn device_name_is_chosen_from_detected_devices() -> AppResult {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("config.toml");
        std::fs::write(&file, "[[compositor.device]]\nname = '*Touchpad'\n")?;
        let mut app = Settings::new(file)?;
        app.page = PAGES
            .iter()
            .position(|p| p.title == "Input & devices")
            .unwrap();
        app.input_tab = 1;
        app.devices = Some(vec!["Mouse".into(), "Keyboard".into()]);
        app.render()?;
        let mut name = path("compositor.device");
        name.push(forms::Part::Index(0));
        app.expanded.insert(name.clone());
        app.render()?;
        name.push(forms::Part::Key("name".into()));
        let id = ElementId(forms::id(&name, "control"));
        let Some(Op::Choose(_, choices)) = app.actions.get(&id) else {
            panic!("expected a device dropdown")
        };
        let names: Vec<_> = choices
            .iter()
            .map(|v| v.as_ref().and_then(Value::as_str))
            .collect();
        assert_eq!(names, [Some("*Touchpad"), Some("Mouse"), Some("Keyboard")]);
        let mut ctx = AppContext::headless([1040.0, 760.0], 1.0);
        app.action(Action::Selected(id, 2), &mut ctx)?;
        assert_eq!(
            forms::get(&app.draft, &name),
            Some(&Value::from("Keyboard"))
        );
        Ok(())
    }

    #[test]
    fn environment_page_edits_session_variables() -> AppResult {
        let dir = tempfile::tempdir()?;
        let env_file = dir.path().join("environment");
        std::fs::write(&env_file, "# mine\nKEEP=1\nDROP=2\n")?;
        let mut app = Settings::new(dir.path().join("config.toml"))?;
        app.page = PAGES.iter().position(|p| p.title == "Environment").unwrap();
        app.render()?;
        let mut ctx = AppContext::headless([1040.0, 760.0], 1.0);
        let list = path("environment");
        let item = |index| {
            let mut item = list.clone();
            item.push(forms::Part::Index(index));
            item
        };
        app.action(
            Action::Activated(ElementId(forms::id(&item(1), "remove"))),
            &mut ctx,
        )?;
        app.action(
            Action::Activated(ElementId(forms::id(&list, "add"))),
            &mut ctx,
        )?;
        for (role, text) in [("name", "GDK_SCALE"), ("value", "2")] {
            let id = ElementId(forms::id(&item(1), role));
            app.action(Action::TextChanged(id, text.into()), &mut ctx)?;
        }
        app.environment.as_mut().map_err(|e| e.clone())?.save()?;
        assert_eq!(
            std::fs::read_to_string(&env_file)?,
            "# mine\nKEEP=1\nGDK_SCALE=2\n"
        );
        Ok(())
    }

    #[test]
    fn cli_parses_version_and_help_flags() {
        assert_eq!(parse_args(&[]).unwrap(), CliAction::Run);
        assert_eq!(
            parse_args(&["--version".into()]).unwrap(),
            CliAction::PrintVersion
        );
        assert_eq!(parse_args(&["-V".into()]).unwrap(), CliAction::PrintVersion);
        assert_eq!(
            parse_args(&["--help".into()]).unwrap(),
            CliAction::PrintHelp
        );
        assert!(parse_args(&["--unknown".into()]).is_err());
    }

    #[test]
    fn accessibility_page_only_exposes_reduced_motion() {
        let accessibility = PAGES
            .iter()
            .find(|page| page.title == "Accessibility")
            .expect("accessibility page");
        assert_eq!(accessibility.fields, &["portal.reduced_motion"]);
    }

    #[test]
    fn desktop_theme_uses_effective_appearance() -> AppResult {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("config.toml");
        std::fs::write(
            &file,
            "[appearance.theme]\nmode = 'system'\ncontrast = 'high'\nchroma = 'monochrome'\n",
        )?;
        let (policy, _) = DesktopTheme(file).selected();
        assert_eq!(policy.scheme, Theme::Dark);
        assert_eq!(policy.contrast, Contrast::High);
        assert_eq!(policy.chroma, Chroma::Monochrome);
        Ok(())
    }

    #[test]
    fn connected_display_modes_update_the_selected_rule() -> AppResult {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("config.toml");
        std::fs::write(&file, "[[compositor.output.display]]\nname = 'DP-1'\n")?;
        let mut app = Settings::new(file)?;
        let mut ctx = AppContext::headless([1040.0, 760.0], 1.0);
        let mode = displays::Mode {
            width: 2560,
            height: 1440,
            refresh: 59940,
        };
        app.displays = Some(vec![
            displays::Display {
                name: "DP-1".into(),
                position: Some([-2560, 0]),
                size: Some([2560, 1440]),
                current: Some(mode),
                modes: vec![mode],
                ..Default::default()
            },
            displays::Display {
                name: "eDP-1".into(),
                position: Some([0, 0]),
                size: Some([1920, 1080]),
                ..Default::default()
            },
        ]);
        app.page = PAGES
            .iter()
            .position(|page| page.title == "Display")
            .unwrap();
        app.render()?;
        let edit = *app
            .actions
            .iter()
            .find(|(_, op)| matches!(op, Op::ConfigureDisplay(_, Some(0))))
            .unwrap()
            .0;
        app.action(Action::Activated(edit), &mut ctx)?;
        assert_eq!(app.draft, app.baseline);

        let mut field = path("compositor.output.display");
        field.extend([forms::Part::Index(0), forms::Part::Key("mode".into())]);
        app.action(
            Action::TextChanged(ElementId(forms::id(&field, "control")), "bad mode".into()),
            &mut ctx,
        )?;
        app.action(
            Action::Selected(ElementId(forms::id(&field, "picker")), 1),
            &mut ctx,
        )?;
        app.flush_edits().map_err(|error| error.to_string())?;
        assert_eq!(
            get(&app.draft, &field).and_then(Value::as_str),
            Some("2560x1440@59.94")
        );
        Ok(())
    }

    #[test]
    fn workspace_mode_and_display_controls_work() -> AppResult {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("config.toml");
        let mut app = Settings::new(file.clone())?;
        let mut ctx = AppContext::headless([1040.0, 760.0], 1.0);

        // Display page: add first override even when `compositor.output.display` is omitted.
        app.page = PAGES.iter().position(|p| p.title == "Display").unwrap();
        app.display_tab = 1;
        app.render()?;
        let displays = path("compositor.output.display");
        app.action(
            Action::Activated(ElementId(forms::id(&displays, "add"))),
            &mut ctx,
        )?;
        let mut display = displays.clone();
        display.push(forms::Part::Index(0));
        let field = |name: &str| {
            let mut p = display.clone();
            p.push(forms::Part::Key(name.into()));
            p
        };
        app.action(
            Action::TextChanged(
                ElementId(forms::id(&field("name"), "control")),
                "DP-1".into(),
            ),
            &mut ctx,
        )?;
        app.action(
            Action::TextChanged(
                ElementId(forms::id(&field("mode"), "control")),
                "2560x1440@144".into(),
            ),
            &mut ctx,
        )?;
        app.action(
            Action::TextChanged(
                ElementId(forms::id(&field("position"), "control")),
                "1920, 0".into(),
            ),
            &mut ctx,
        )?;
        app.action(
            Action::Toggled(ElementId(forms::id(&field("workspaces"), "control")), true),
            &mut ctx,
        )?;

        // Workspaces page: switch mode to globally_unique.
        app.page = PAGES.iter().position(|p| p.title == "Workspaces").unwrap();
        app.render()?;
        let mode_path = path("compositor.workspace.mode");
        let mode_id = ElementId(forms::id(&mode_path, "control"));
        let Some(Op::Choose(_, mode_choices)) = app.actions.get(&mode_id) else {
            panic!("expected workspace mode dropdown")
        };
        let unique_index = mode_choices
            .iter()
            .position(|v| v.as_ref().and_then(Value::as_str) == Some("globally_unique"))
            .unwrap();
        app.action(Action::Selected(mode_id, unique_index as _), &mut ctx)?;

        // Display page now exposes workspace IDs for globally_unique mode.
        app.page = PAGES.iter().position(|p| p.title == "Display").unwrap();
        app.display_tab = 1;
        app.render()?;
        let mut ws_count = field("workspaces");
        ws_count.push(forms::Part::Key("count".into()));
        let mut ws_ids = field("workspaces");
        ws_ids.push(forms::Part::Key("ids".into()));
        let ids_id = ElementId(forms::id(&ws_ids, "control"));
        assert!(app.actions.contains_key(&ids_id));
        app.action(
            Action::TextChanged(ElementId(forms::id(&ws_count, "control")), "2".into()),
            &mut ctx,
        )?;
        app.action(Action::TextChanged(ids_id, "2, 4".into()), &mut ctx)?;

        // Flush and verify saved config.
        app.flush_edits().map_err(|e| e.to_string())?;
        config::save(&file, &app.baseline, &app.draft, |_| Ok(())).map_err(|e| e.to_string())?;
        let saved = config::load(&file).map_err(|e| e.to_string())?.values;
        let typed: Config = saved.try_into()?;
        assert_eq!(
            typed.compositor.workspace.mode,
            knave_config::WorkspaceMode::GloballyUnique
        );
        let rule = &typed.compositor.output.display[0];
        assert_eq!(rule.name, "DP-1");
        assert_eq!(rule.mode.as_deref(), Some("2560x1440@144"));
        assert_eq!(rule.position, Some([1920, 0]));
        assert_eq!(rule.workspaces.as_ref().unwrap().ids, vec![2, 4]);

        // Removing the last display override drops the optional array cleanly.
        app.load();
        app.page = PAGES.iter().position(|p| p.title == "Display").unwrap();
        app.display_tab = 1;
        app.render()?;
        app.action(
            Action::Activated(ElementId(forms::id(&display, "remove"))),
            &mut ctx,
        )?;
        assert!(forms::get(&app.draft, &displays).is_none());

        // Invalid position and workspace IDs fail cleanly during flush.
        app.edits.insert(
            field("position"),
            forms::Edit {
                text: "200000, 0".into(),
                kind: forms::FieldKind::Position,
                optional: true,
            },
        );
        assert!(app.flush_edits().is_err());
        app.edits.clear();
        app.edits.insert(
            ws_ids,
            forms::Edit {
                text: "0, 2".into(),
                kind: forms::FieldKind::WorkspaceIds,
                optional: true,
            },
        );
        assert!(app.flush_edits().is_err());
        Ok(())
    }

    #[test]
    fn synchronized_mode_hides_new_display_workspace_toggle_and_allows_ten_rule_workspaces()
    -> AppResult {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("config.toml");
        std::fs::write(
            &file,
            "[compositor.workspace]\nmode = 'synchronized'\npredefined = 2\n\n[[compositor.output.display]]\nname = 'DP-1'\n\n[[compositor.window_rules.application]]\napp_id = 'org.example.App'\n",
        )?;
        let mut app = Settings::new(file)?;
        app.page = PAGES.iter().position(|p| p.title == "Display").unwrap();
        app.display_tab = 1;
        let mut display = path("compositor.output.display");
        display.push(forms::Part::Index(0));
        app.expanded.insert(display.clone());
        app.render()?;
        display.push(forms::Part::Key("workspaces".into()));
        assert!(
            !app.actions
                .contains_key(&ElementId(forms::id(&display, "control")))
        );

        app.page = PAGES
            .iter()
            .position(|p| p.title == "Window rules")
            .unwrap();
        let mut rule = path("compositor.window_rules.application");
        rule.push(forms::Part::Index(0));
        app.expanded.insert(rule.clone());
        app.render()?;
        rule.push(forms::Part::Key("workspace".into()));
        let Some(Op::Choose(_, choices)) = app.actions.get(&ElementId(forms::id(&rule, "control")))
        else {
            panic!("expected workspace dropdown")
        };
        assert_eq!(choices.len(), 11);
        Ok(())
    }

    #[test]
    fn shortcuts_include_monitor_dispatches_and_updates_page_toggles() -> AppResult {
        let dir = tempfile::tempdir()?;
        let mut app = Settings::new(dir.path().join("config.toml"))?;
        let mut ctx = AppContext::headless([1040.0, 760.0], 1.0);

        app.page = PAGES.iter().position(|p| p.title == "Shortcuts").unwrap();
        app.render()?;
        let mut binding = path("compositor.bind");
        app.action(
            Action::Activated(ElementId(forms::id(&binding, "add"))),
            &mut ctx,
        )?;
        binding.push(forms::Part::Index(0));
        binding.push(forms::Part::Key("dispatch".into()));
        let Some(Op::Choose(_, choices)) =
            app.actions.get(&ElementId(forms::id(&binding, "control")))
        else {
            panic!("expected dispatch dropdown")
        };
        for action in [
            "focus-next-monitor",
            "focus-previous-monitor",
            "move-to-next-monitor",
            "move-to-previous-monitor",
        ] {
            assert!(
                choices
                    .iter()
                    .any(|v| v.as_ref().and_then(Value::as_str) == Some(action)),
                "missing dispatch {action}"
            );
        }

        app.page = PAGES.iter().position(|p| p.title == "Updates").unwrap();
        app.render()?;
        let check = ElementId(forms::id(&path("updates.check"), "control"));
        app.action(Action::Toggled(check, false), &mut ctx)?;
        assert_eq!(
            forms::get(&app.draft, &path("updates.check")),
            Some(&Value::Boolean(false))
        );
        Ok(())
    }

    #[test]
    fn layout_shortcuts_offer_valid_arguments() -> AppResult {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("config.toml");
        std::fs::write(
            &file,
            "[[compositor.bind]]\nkeys = 'F9'\ndispatch = 'set-master-position'\nargs = ['left']\n",
        )?;
        let mut app = Settings::new(file)?;
        app.page = PAGES
            .iter()
            .position(|page| page.title == "Shortcuts")
            .unwrap();
        let mut entry = path("compositor.bind");
        entry.push(forms::Part::Index(0));
        app.expanded.insert(entry.clone());
        app.render()?;

        let mut ctx = AppContext::headless([1040.0, 760.0], 1.0);
        let mut args = entry.clone();
        args.extend(path("args"));
        let args_id = ElementId(forms::id(&args, "control"));
        app.action(Action::Selected(args_id, 3), &mut ctx)?;
        assert_eq!(
            get(&app.draft, &args),
            Some(&Value::Array(vec!["bottom".into()]))
        );

        entry.extend(path("dispatch"));
        let dispatch = ElementId(forms::id(&entry, "control"));
        for (name, selection) in [
            ("cycle-master-position", Some(1)),
            ("reset-layout", None),
            ("promote-master", None),
        ] {
            let Some(Op::Choose(_, options)) = app.actions.get(&dispatch) else {
                panic!("missing dispatch picker");
            };
            let index = options
                .iter()
                .position(|value| value.as_ref().and_then(Value::as_str) == Some(name))
                .unwrap();
            app.action(Action::Selected(dispatch, index as u64), &mut ctx)?;
            assert_eq!(get(&app.draft, &args), Some(&Value::Array(vec![])));
            if let Some(index) = selection {
                app.action(Action::Selected(args_id, index), &mut ctx)?;
                assert_eq!(
                    get(&app.draft, &args),
                    Some(&Value::Array(vec!["previous".into()]))
                );
            }
        }
        Ok(())
    }

    #[test]
    fn notification_placement_controls_edit_and_validate_together() -> AppResult {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("config.toml");
        std::fs::write(&file, "[notifications]\nbanner_monitor = 'focused'\n")?;
        let mut app = Settings::new(file.clone())?;
        app.page = PAGES
            .iter()
            .position(|page| page.title == "Notifications")
            .unwrap();
        app.render()?;
        let mut ctx = AppContext::headless([1040.0, 760.0], 1.0);

        let monitor = path("notifications.banner_monitor");
        let monitor_id = ElementId(forms::id(&monitor, "control"));
        let Some(Op::Choose(_, options)) = app.actions.get(&monitor_id) else {
            panic!("missing banner monitor choices");
        };
        assert_eq!(
            options,
            &[
                Some(Value::String("primary".into())),
                Some(Value::String("focused".into())),
                Some(Value::String("all".into())),
                Some(Value::String("outputs".into())),
            ]
        );
        app.action(Action::Selected(monitor_id, 3), &mut ctx)?;
        let invalid = match config::save(&file, &app.baseline, &app.draft, |_| Ok(())) {
            Ok(_) => panic!("outputs mode without a matching output must be rejected"),
            Err(error) => error,
        };
        assert!(
            invalid
                .to_string()
                .contains("banner_outputs must not be empty")
        );
        assert_eq!(
            std::fs::read_to_string(&file)?,
            "[notifications]\nbanner_monitor = 'focused'\n"
        );

        let outputs = path("notifications.banner_outputs");
        app.action(
            Action::Activated(ElementId(forms::id(&outputs, "add"))),
            &mut ctx,
        )?;
        app.render()?;
        let mut output = outputs.clone();
        output.push(forms::Part::Index(0));
        let output_id = ElementId(forms::id(&output, "control"));
        app.action(Action::TextChanged(output_id, "DP-*".into()), &mut ctx)?;

        let limit = path("notifications.max_banner_outputs");
        let limit_id = ElementId(forms::id(&limit, "control"));
        let Some(Op::Edit(_, forms::FieldKind::Value(Value::Integer(_)), true)) =
            app.actions.get(&limit_id)
        else {
            panic!("maximum output count should be an optional integer");
        };
        app.action(Action::TextChanged(limit_id, "4".into()), &mut ctx)?;
        app.flush_edits()?;

        let saved = config::save(&file, &app.baseline, &app.draft, |_| Ok(()))?;
        assert_eq!(
            saved.values["notifications"]["banner_monitor"].as_str(),
            Some("outputs")
        );
        assert_eq!(
            saved.values["notifications"]["banner_outputs"][0].as_str(),
            Some("DP-*")
        );
        assert_eq!(
            saved.values["notifications"]["max_banner_outputs"].as_integer(),
            Some(4)
        );
        Ok(())
    }

    #[test]
    fn filtered_navigation_and_schedule_keep_pending_changes() -> AppResult {
        let dir = tempfile::tempdir()?;
        let mut app = Settings::new(dir.path().join("config.toml"))?;
        let mut ctx = AppContext::headless([1560., 946.], 1.);
        app.action(
            Action::TextChanged(ElementId(FILTER), "wallpaper".into()),
            &mut ctx,
        )?;
        assert!(app.scene.widget(ElementId(NAV + 1)).is_some());
        assert!(app.scene.widget(ElementId(NAV + 2)).is_none());
        app.action(
            Action::TextChanged(ElementId(FILTER), String::new()),
            &mut ctx,
        )?;
        app.action(Action::Activated(ElementId(NAV + 13)), &mut ctx)?;
        let enabled = ElementId(forms::id(
            &path("quick_settings.night_light.enabled"),
            "control",
        ));
        app.action(Action::Toggled(enabled, true), &mut ctx)?;
        app.action(Action::Toggled(ElementId(NIGHT_SCHEDULE), true), &mut ctx)?;
        let start = path("quick_settings.night_light.start");
        app.action(
            Action::TextChanged(ElementId(forms::id(&start, "control")), "21:30".into()),
            &mut ctx,
        )?;
        app.action(Action::Activated(ElementId(SAVE)), &mut ctx)?;
        assert_eq!(get(&app.draft, &start), Some(&Value::Integer(1290)));
        Ok(())
    }

    #[test]
    fn gesture_choices_update_the_last_matching_override() -> AppResult {
        let dir = tempfile::tempdir()?;
        let mut app = Settings::new(dir.path().join("config.toml"))?;
        let mut ctx = AppContext::headless([1040., 760.], 1.);
        app.action(Action::Activated(ElementId(NAV + 9)), &mut ctx)?;
        for choice in [1, 0] {
            app.action(Action::Selected(ElementId(78002), choice), &mut ctx)?;
        }
        let bindings = app.draft["compositor"]["gesture"]["bind"]
            .as_array()
            .unwrap();
        assert_eq!(bindings.len(), 1);
        assert_eq!(bindings[0]["action"].as_str(), Some("workspace"));
        Ok(())
    }

    #[test]
    fn all_pages_render_with_current_defaults() -> AppResult {
        let dir = tempfile::tempdir()?;
        let mut app = Settings::new(dir.path().join("config.toml"))?;
        assert!(app.loaded);
        app.session_options = true;
        for (index, page) in PAGES.iter().enumerate() {
            app.page = index;
            let tabs = match page.title {
                "Display" => DISPLAY_TABS.len(),
                "Input & devices" => 2,
                "Windows" => WINDOW_TABS.len(),
                "Window rules" => RULE_TABS.len(),
                "Status bar" => BAR_TABS.len(),
                _ => 1,
            };
            for tab in 0..tabs {
                app.display_tab = tab;
                app.input_tab = tab;
                app.window_tab = tab;
                app.rule_tab = tab;
                app.bar_tab = tab;
                app.render()?;
            }
        }
        Ok(())
    }
}
