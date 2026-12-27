use std::{
    collections::{HashMap, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
};

use knave_ui::{HeadingLevel, toolkit::*};
use toml::{Table, Value};

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum Part {
    Key(String),
    Index(usize),
}

pub type Path = Vec<Part>;

pub fn path(keys: &str) -> Path {
    keys.split('.').map(|key| Part::Key(key.into())).collect()
}

pub fn get<'a>(mut value: &'a Value, path: &[Part]) -> Option<&'a Value> {
    for part in path {
        value = match part {
            Part::Key(key) => value.get(key.as_str())?,
            Part::Index(index) => value.get(*index)?,
        };
    }
    Some(value)
}

pub fn get_mut<'a>(mut value: &'a mut Value, path: &[Part]) -> Option<&'a mut Value> {
    for part in path {
        value = match part {
            Part::Key(key) => value.get_mut(key.as_str())?,
            Part::Index(index) => value.get_mut(*index)?,
        };
    }
    Some(value)
}

pub fn set(root: &mut Value, path: &[Part], value: Option<Value>) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let Some(parent) = get_mut(root, parents) else {
        return;
    };
    match (last, parent, value) {
        (Part::Key(key), Value::Table(table), Some(value)) => {
            table.insert(key.clone(), value);
        }
        (Part::Key(key), Value::Table(table), None) => {
            table.remove(key);
        }
        (Part::Index(index), Value::Array(items), Some(value)) => items[*index] = value,
        (Part::Index(index), Value::Array(items), None) => {
            items.remove(*index);
        }
        _ => {}
    }
}

pub fn select(root: &mut Value, path: &[Part], value: Option<Value>) {
    if schema_key(path) == "compositor.bind.*.dispatch" {
        let args = child(&path[..path.len() - 1], Part::Key("args".into()));
        let previous = get(root, path).and_then(Value::as_str);
        let items = get(root, &args)
            .and_then(Value::as_array)
            .map(Vec::as_slice);
        let replacement = match value.as_ref().and_then(Value::as_str) {
            Some("screenshot") if !matches!(items, Some([mode, dest]) if crate::config::valid_capture(mode.as_str(), dest.as_str())) => {
                Some(vec!["region".into(), "save".into()])
            }
            Some("set-master-position") if !matches!(items, Some([position]) if crate::layout::POSITIONS.iter().any(|(choice, _)| position.as_str() == Some(choice.as_str()))) => {
                Some(vec!["left".into()])
            }
            Some("cycle-master-position") if !matches!(items, Some([direction]) if matches!(direction.as_str(), Some("next" | "previous"))) => {
                Some(vec![])
            }
            Some("promote-master" | "reset-layout") => Some(vec![]),
            Some("screenshot" | "set-master-position" | "cycle-master-position") => None,
            _ if matches!(
                previous,
                Some("set-master-position" | "cycle-master-position")
            ) =>
            {
                Some(vec![])
            }
            _ => None,
        };
        if let Some(replacement) = replacement {
            set(root, &args, Some(Value::Array(replacement)));
        }
    }
    if schema_key(path) == "compositor.gesture.bind.*.direction" {
        let action = child(&path[..path.len() - 1], Part::Key("action".into()));
        if get(root, &action).and_then(Value::as_str) != Some("none") {
            let name = if value.as_ref().and_then(Value::as_str) == Some("vertical") {
                "overview"
            } else {
                "workspace"
            };
            set(root, &action, Some(Value::String(name.into())));
        }
    }
    set(root, path, value);
}

pub fn dispatch_changes_arguments(root: &Value, path: &[Part], next: Option<&Value>) -> bool {
    schema_key(path) == "compositor.bind.*.dispatch"
        && (matches!(
            next.and_then(Value::as_str),
            Some(
                "screenshot"
                    | "set-master-position"
                    | "cycle-master-position"
                    | "promote-master"
                    | "reset-layout"
            )
        ) || matches!(
            get(root, path).and_then(Value::as_str),
            Some("set-master-position" | "cycle-master-position")
        ))
}

fn schema_key(path: &[Part]) -> String {
    path.iter()
        .map(|part| match part {
            Part::Key(key) => key.as_str(),
            Part::Index(_) => "*",
        })
        .collect::<Vec<_>>()
        .join(".")
}

fn child(path: &[Part], part: Part) -> Path {
    let mut child = path.to_vec();
    child.push(part);
    child
}

pub fn id(path: &[Part], role: &str) -> u64 {
    let mut hash = DefaultHasher::new();
    (path, role).hash(&mut hash);
    hash.finish() | (1 << 63)
}

pub fn title(text: &str) -> String {
    let mut result = text.replace(['_', '-'], " ");
    if let Some(first) = result.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    result
}

#[derive(Clone, Debug, PartialEq)]
pub enum FieldKind {
    Value(Value),
    Position,
    WorkspaceIds,
    ClockTime,
}

#[derive(Clone)]
pub enum Op {
    Pick(crate::apps::List, Option<Path>),
    ConfigureDisplay(String, Option<usize>),
    Toggle(Path),
    ToggleTable(Path, Value),
    Indicator(String),
    Swipe(&'static str, &'static str),
    Temperature,
    Preset(Path, Vec<Value>),
    PickModule(u64),
    BarDrop(String, usize),
    Choose(Path, Vec<Option<Value>>),
    Edit(Path, FieldKind, bool),
    Add(Path, Value),
    AddDevice(Vec<String>),
    Undo(Path),
    Remove(Path),
    Move(Path, usize, usize),
    Expand(Path),
    EnvName(usize),
    EnvValue(usize),
    EnvRemove(usize),
    EnvAdd,
}

#[derive(Clone)]
pub struct Edit {
    pub text: String,
    pub kind: FieldKind,
    pub optional: bool,
}

impl Edit {
    pub fn value(&self) -> crate::config::Result<Option<Value>> {
        let input = self.text.trim();
        if self.optional && input.is_empty() {
            return Ok(None);
        }
        Ok(Some(match &self.kind {
            FieldKind::Value(Value::Integer(_)) => Value::Integer(input.parse()?),
            FieldKind::Value(Value::Float(_)) => {
                let value: f64 = input.parse()?;
                if !value.is_finite() {
                    return Err("Enter a finite number.".into());
                }
                Value::Float(value)
            }
            FieldKind::Value(Value::String(_)) => Value::String(self.text.clone()),
            FieldKind::ClockTime => {
                let (hour, minute) = input.split_once(':').ok_or("Enter a time like 20:00.")?;
                let (hour, minute): (u8, u8) = (hour.parse()?, minute.parse()?);
                if hour > 23 || minute > 59 {
                    return Err("Enter a 24-hour time between 00:00 and 23:59.".into());
                }
                Value::Integer(i64::from(hour) * 60 + i64::from(minute))
            }
            FieldKind::Position => {
                let coords = parse_position(input)?;
                Value::Array(
                    coords
                        .into_iter()
                        .map(|c| Value::Integer(i64::from(c)))
                        .collect(),
                )
            }
            FieldKind::WorkspaceIds => {
                let ids = parse_workspace_ids(input)?;
                Value::Array(
                    ids.into_iter()
                        .map(|id| Value::Integer(i64::from(id)))
                        .collect(),
                )
            }
            _ => return Err("Unsupported field type.".into()),
        }))
    }
}

fn parse_position(input: &str) -> crate::config::Result<[i32; 2]> {
    let parts: Vec<_> = input.split(',').map(str::trim).collect();
    if parts.len() != 2 {
        return Err("Enter x, y integers between -100000 and 100000.".into());
    }
    let parse_coord = |raw: &str| -> crate::config::Result<i32> {
        let value: i32 = raw
            .parse()
            .map_err(|_| "Enter x, y integers between -100000 and 100000.")?;
        if !(-100_000..=100_000).contains(&value) {
            return Err("Position must be within -100000..=100000.".into());
        }
        Ok(value)
    };
    Ok([parse_coord(parts[0])?, parse_coord(parts[1])?])
}

fn format_position(value: Option<&Value>) -> String {
    match value.and_then(Value::as_array).map(Vec::as_slice) {
        Some([Value::Integer(x), Value::Integer(y)]) => format!("{x}, {y}"),
        _ => String::new(),
    }
}

fn parse_workspace_ids(input: &str) -> crate::config::Result<Vec<u32>> {
    let mut ids = Vec::new();
    for part in input.split(',') {
        let raw = part.trim();
        let id: u32 = raw
            .parse()
            .map_err(|_| "Enter comma-separated workspace IDs between 1 and 4096.")?;
        if !(1..=4096).contains(&id) {
            return Err("Workspace IDs must be between 1 and 4096.".into());
        }
        if ids.contains(&id) {
            return Err(format!("Workspace ID {id} is listed twice.").into());
        }
        ids.push(id);
    }
    Ok(ids)
}

fn format_workspace_ids(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_integer)
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}

pub const BAR_GROUPS: [&str; 3] = ["shell.bar.left", "shell.bar.center", "shell.bar.right"];
const INDICATORS: &str = "shell.bar.system.items";

pub fn swipe_matches(binding: &Value, direction: &str) -> bool {
    binding.get("fingers").and_then(Value::as_integer) == Some(3)
        && binding.get("direction").and_then(Value::as_str) == Some(direction)
}

fn bar_items<'a>(draft: &'a Value, key: &str) -> crate::config::Result<&'a Vec<Value>> {
    get(draft, &path(key))
        .and_then(Value::as_array)
        .ok_or_else(|| format!("Missing {key} list").into())
}

pub fn bar_preview(draft: &Value) -> Element {
    let sections = BAR_GROUPS
        .iter()
        .enumerate()
        .map(|(index, group)| {
            let items = bar_items(draft, group)
                .map(Vec::as_slice)
                .unwrap_or_default();
            Element::new(75_000 + index as u64, Widget::Panel)
                .class("plain")
                .layout(
                    Layout::new()
                        .flow(Flow::Row)
                        .justify([Justify::Start, Justify::Center, Justify::End][index])
                        .align(Align::Center)
                        .gap(8.0),
                )
                .children(
                    items
                        .iter()
                        .enumerate()
                        .map(|(position, item)| {
                            let name = item.as_str().unwrap_or_default();
                            let caption = match name {
                                "launcher" => "◆".into(),
                                "workspaces" => "▣ ▫ ▫".into(),
                                "window_title" => "Terminal".into(),
                                "clock" => "16:24".into(),
                                "tray" => "↗".into(),
                                "notifications" => "●".into(),
                                "system" => {
                                    return Element::action_button(
                                        crate::SYSTEM_PREVIEW,
                                        "◉ ◖",
                                        ButtonVariant::Secondary,
                                    )
                                    .layout(
                                        Layout::new()
                                            .width(Length::Px(56.))
                                            .height(Length::Px(30.)),
                                    );
                                }
                                _ => title(name),
                            };
                            crate::text(75_100 + 100 * index as u64 + position as u64, caption)
                                .layout(Layout::new().width(Length::Auto))
                        })
                        .collect(),
                )
        })
        .collect();
    Element::new(75_003, Widget::Panel)
        .class("bar-preview")
        .layout(Layout::new().flow(Flow::Grid { columns: 3 }))
        .children(sections)
}

pub fn indicator_preview(draft: &Value) -> Element {
    let enabled = bar_items(draft, INDICATORS)
        .map(Vec::as_slice)
        .unwrap_or_default();
    Element::new(75_500, Widget::Panel)
        .class("settings-group")
        .layout(Layout::new().max_width(280.0))
        .children(
            std::iter::once(Element::heading(75_501, "System", HeadingLevel::H2))
                .chain(enabled.iter().enumerate().map(|(index, item)| {
                    crate::text(
                        75_510 + index as u64,
                        title(item.as_str().unwrap_or_default()),
                    )
                }))
                .collect(),
        )
}

pub const MODULES: [&str; 12] = [
    "launcher",
    "workspaces",
    "window_title",
    "clock",
    "tray",
    "notifications",
    "system",
    "battery",
    "bluetooth",
    "microphone",
    "brightness",
    "power",
];

pub fn module_source(draft: &Value, name: &str) -> Option<u64> {
    BAR_GROUPS.iter().enumerate().find_map(|(section, key)| {
        let index = bar_items(draft, key)
            .ok()?
            .iter()
            .position(|v| v.as_str() == Some(name))?;
        Some(section as u64 * 1_000_000 + index as u64 + 1)
    })
}

fn chip_rows(base: u64, width: f32, chips: Vec<Element>) -> Vec<Element> {
    let mut rows = Vec::new();
    let mut line = Vec::new();
    let mut used = 0.;
    for chip in chips {
        let Length::Px(w) = chip.layout.width else {
            unreachable!()
        };
        if !line.is_empty() && used + w > width {
            rows.push(std::mem::take(&mut line));
            used = 0.;
        }
        used += w + 6.;
        line.push(chip);
    }
    if !line.is_empty() {
        rows.push(line);
    }
    rows.into_iter()
        .enumerate()
        .map(|(i, line)| {
            Element::new(base + i as u64, Widget::Panel)
                .class("plain")
                .layout(Layout::new().flow(Flow::Row).gap(6.))
                .children(line)
        })
        .collect()
}

fn chip(id: u64, name: &str, selected: bool) -> Element {
    let label = title(name);
    let width = label.len() as f32 * 8.4 + 24.;
    Element::new(id, Widget::Selectable { label, selected })
        .class("module")
        .layout(
            Layout::new()
                .width(Length::Px(width))
                .height(Length::Px(34.)),
        )
}

pub fn module_editor(
    draft: &Value,
    actions: &mut HashMap<ElementId, Op>,
    pick: Option<u64>,
    width: f32,
) -> crate::config::Result<Vec<Element>> {
    let mut rows = vec![Element::heading(490, "Available modules", HeadingLevel::H2)];
    let tiles = MODULES
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let item = 500 + i as u64 * 10;
            let payload = 3_000_001 + i as u64;
            actions.insert(ElementId(item), Op::PickModule(payload));
            chip(item, name, pick == Some(payload)).drag_source(payload, title(name))
        })
        .collect();
    rows.extend(chip_rows(76_000, width - 40., tiles));
    rows.push(
        crate::text(
            491,
            "Drag a module onto the bar. Drop it back here to remove it.",
        )
        .class("muted"),
    );
    actions.insert(ElementId(8_492_001), Op::BarDrop("palette".into(), 0));
    let mut content = vec![
        Element::new(8_492_001, Widget::Panel)
            .class("settings-group")
            .children(rows)
            .drop_target(),
    ];
    let mut zones = Vec::new();
    let mut editor = None;
    for (section, key) in BAR_GROUPS.iter().enumerate() {
        let group = path(key);
        let items = bar_items(draft, key)?;
        let mut rows = vec![
            crate::text(id(&group, "heading"), ["Left", "Center", "Right"][section]).class("muted"),
        ];
        let mut chips = Vec::new();
        for (index, item) in items.iter().enumerate() {
            let item_path = child(&group, Part::Index(index));
            let payload = section as u64 * 1_000_000 + index as u64 + 1;
            let button = id(&item_path, "section");
            let name = item.as_str().ok_or("Invalid module")?;
            actions.insert(ElementId(button), Op::PickModule(payload));
            chips.push(
                chip(button, name, pick == Some(payload))
                    .drag_source(payload, title(name))
                    .drop_target(),
            );
            if pick == Some(payload) {
                let mut buttons = vec![crate::text(76_220, "Move to")];
                for (i, label) in ["Left", "Center", "Right", "Earlier", "Later"]
                    .iter()
                    .enumerate()
                {
                    if (i == 3 && index == 0) || (i == 4 && index + 1 == items.len()) {
                        continue;
                    }
                    let mut button = crate::small_button(
                        crate::MOVE_MODULE + i as u64,
                        label,
                        ButtonVariant::Secondary,
                    );
                    button.enabled = i != section;
                    buttons.push(button);
                }
                editor = Some(crate::card(
                    76_200,
                    &title(name),
                    vec![
                        Element::new(76_221, Widget::Panel)
                            .class("settings-row")
                            .layout(Layout::new().flow(Flow::Row).align(Align::Center))
                            .children(buttons),
                        Element::new(76_222, Widget::Panel)
                            .class("settings-row")
                            .layout(Layout::new().flow(Flow::Row).justify(Justify::SpaceBetween))
                            .children(vec![
                                crate::footer_button(
                                    crate::MOVE_MODULE + 5,
                                    "Remove module",
                                    ButtonVariant::Secondary,
                                ),
                                crate::small_button(
                                    crate::MOVE_MODULE + 6,
                                    "Done",
                                    ButtonVariant::Secondary,
                                ),
                            ]),
                    ],
                ));
            }
        }
        if pick.is_some_and(|p| p >= 3_000_001) {
            chips.push(chip(crate::MOVE_MODULE + section as u64, "Add here", false));
        }
        rows.extend(chip_rows(
            76_050 + section as u64 * 30,
            (width - 16.) / 3. - 18.,
            chips,
        ));
        let list = id(&group, "list");
        actions.insert(ElementId(list), Op::BarDrop(key.to_string(), items.len()));
        zones.push(
            Element::new(list, Widget::Panel)
                .class("zone")
                .children(rows)
                .drop_target(),
        );
    }
    let lines = zones
        .iter()
        .map(|zone| zone.children.len() - 1)
        .max()
        .unwrap_or(1)
        .max(1);
    for zone in &mut zones {
        zone.layout.min_height = Some(36. + lines as f32 * 40.);
    }
    content.push(
        Element::new(75_600, Widget::Panel)
            .class("plain")
            .layout(Layout::new().flow(Flow::Grid { columns: 3 }).gap(8.))
            .children(zones),
    );
    content.extend(editor);
    Ok(content)
}

pub struct Form<'a> {
    pub catalog: &'a knave_apps::Catalog,
    pub draft: &'a Value,
    pub edits: &'a HashMap<Path, Edit>,
    pub expanded: &'a std::collections::HashSet<Path>,
    pub actions: &'a mut HashMap<ElementId, Op>,
    pub devices: Option<&'a [String]>,
    pub displays: &'a [crate::displays::Display],
}

impl Form<'_> {
    pub fn fields(&mut self, keys: &[&str]) -> crate::config::Result<Vec<Element>> {
        keys.iter()
            .map(|keys| {
                let path = path(keys);
                let label = label(&path);
                self.field(&path, &label, get(self.draft, &path), true)
            })
            .collect()
    }

    pub fn preset(
        &mut self,
        key: &str,
        caption: &str,
        options: Vec<(&str, Value)>,
    ) -> crate::config::Result<Vec<Element>> {
        let field = path(key);
        let selected = options
            .iter()
            .position(|(_, value)| Some(value) == get(self.draft, &field));
        let custom =
            selected.is_none() || self.expanded.contains(&field) || self.edits.contains_key(&field);
        let mut items = options
            .iter()
            .enumerate()
            .map(|(i, (label, _))| MenuItem::option(i as u64, *label))
            .collect::<Vec<_>>();
        let custom_index = items.len();
        items.push(MenuItem::option(custom_index as u64, "Custom…"));
        let button = self.register(
            id(&field, "preset"),
            Op::Preset(field.clone(), options.into_iter().map(|(_, v)| v).collect()),
        );
        let mut rows = vec![row(
            &child(&field, Part::Key("preset".into())),
            caption,
            Element::new(
                button,
                Widget::Dropdown {
                    label: caption.into(),
                    items,
                    selected: Some(if custom {
                        custom_index
                    } else {
                        selected.unwrap_or_default()
                    } as u64),
                },
            ),
        )];
        if custom {
            rows.push(self.field(&field, &label(&field), get(self.draft, &field), true)?);
        }
        Ok(rows)
    }

    pub fn gestures(&mut self) -> crate::config::Result<Element> {
        let bindings = get(self.draft, &path("compositor.gesture.bind"))
            .and_then(Value::as_array)
            .ok_or("Missing gesture bindings")?;
        let mut rows = Vec::new();
        for (i, (direction, action, caption, label)) in [
            (
                "horizontal",
                "workspace",
                "←  →   Swipe left or right",
                "Switch workspaces",
            ),
            (
                "vertical",
                "overview",
                "↑  ↓   Swipe up or down",
                "Open or close Overview",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let disabled = bindings
                .iter()
                .rev()
                .find(|b| swipe_matches(b, direction))
                .is_some_and(|b| b["action"].as_str() == Some("none"));
            let button = self.register(78002 + i as u64, Op::Swipe(direction, action));
            rows.push(row(
                &path(direction),
                caption,
                Element::new(
                    button,
                    Widget::Dropdown {
                        label: label.into(),
                        items: vec![
                            MenuItem::option(0, label),
                            MenuItem::option(1, "Do nothing"),
                        ],
                        selected: Some(u64::from(disabled)),
                    },
                ),
            ));
        }
        Ok(crate::card(78000, "Three-finger swipes", rows))
    }

    pub fn quick_settings(&mut self) -> crate::config::Result<Vec<Element>> {
        let enabled = "quick_settings.night_light.enabled";
        let start = "quick_settings.night_light.start";
        let end = "quick_settings.night_light.end";
        let mut night = vec![Element::heading(75_800, "Night Light", HeadingLevel::H2)];
        let enabled_path = path(enabled);
        night.push(self.field(
            &enabled_path,
            "Enable Night Light",
            get(self.draft, &enabled_path),
            true,
        )?);
        if get(self.draft, &path(enabled)).and_then(Value::as_bool) == Some(true) {
            let scheduled = [start, end]
                .iter()
                .any(|key| get(self.draft, &path(key)).is_some());
            let temperature = path("quick_settings.night_light.temperature");
            let kelvin = get(self.draft, &temperature)
                .and_then(Value::as_integer)
                .unwrap_or(4000);
            let slider = self.register(id(&temperature, "control"), Op::Temperature);
            night.push(row(
                &temperature,
                &format!("Warmth · {kelvin} K"),
                Element::new(
                    slider,
                    Widget::Slider(Slider::new(2500., 6500., kelvin as f64, Some(1.))?),
                ),
            ));
            night.push(row(
                &path("night.schedule"),
                "Use a schedule",
                Element::new(
                    crate::NIGHT_SCHEDULE,
                    Widget::Toggle {
                        label: String::new(),
                        checked: scheduled,
                    },
                ),
            ));
            if scheduled {
                for (key, label) in [(start, "Start (24-hour time)"), (end, "End (24-hour time)")] {
                    let path = path(key);
                    let value = self
                        .edits
                        .get(&path)
                        .map(|edit| edit.text.clone())
                        .unwrap_or_else(|| {
                            get(self.draft, &path)
                                .and_then(Value::as_integer)
                                .map(|minutes| format!("{:02}:{:02}", minutes / 60, minutes % 60))
                                .unwrap_or_default()
                        });
                    let control = self.register(
                        id(&path, "control"),
                        Op::Edit(path.clone(), FieldKind::ClockTime, false),
                    );
                    night.push(row(
                        &path,
                        label,
                        Element::new(control, Widget::TextInput(TextEdit::new(value)?)),
                    ));
                }
            }
        }
        let mut battery = vec![Element::heading(75_802, "Battery", HeadingLevel::H2)];
        battery.extend(self.fields(&["quick_settings.charge_limit"])?);
        Ok(vec![
            Element::new(75_801, Widget::Panel)
                .class("settings-group")
                .children(night),
            Element::new(75_803, Widget::Panel)
                .class("settings-group")
                .children(battery),
        ])
    }

    pub fn effects_matrix(&mut self) -> crate::config::Result<Element> {
        let modes = ["tiled", "floating", "maximized"];
        let grid = Layout::new()
            .flow(Flow::Grid { columns: 4 })
            .align(Align::Center);
        let mut rows = vec![
            Element::heading(75_900, "Where window effects apply", HeadingLevel::H2),
            Element::new(75_901, Widget::Panel)
                .class("plain")
                .layout(grid)
                .children(
                    ["Effect", "Tiled", "Floating", "Maximized"]
                        .into_iter()
                        .enumerate()
                        .map(|(i, name)| crate::text(75_910 + i as u64, name))
                        .collect(),
                ),
        ];
        for (index, effect) in ["blur", "borders", "gaps", "opacity", "radius", "shadows"]
            .iter()
            .enumerate()
        {
            let caption = title(effect);
            let mut cells = vec![crate::text(75_930 + index as u64, &caption)];
            for mode in modes {
                let path = path(&format!("compositor.appearance.views.{mode}.{effect}"));
                let control = self.register(id(&path, "control"), Op::Toggle(path.clone()));
                let mut toggle = Element::new(
                    control,
                    Widget::Checkbox {
                        label: String::new(),
                        checked: get(self.draft, &path)
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                    },
                );
                toggle.semantics.name = Some(format!("{} {caption}", title(mode)));
                cells.push(toggle);
            }
            rows.push(
                Element::new(75_950 + index as u64, Widget::Panel)
                    .class("settings-row")
                    .layout(grid)
                    .children(cells),
            );
        }
        Ok(Element::new(75_902, Widget::Panel)
            .class("settings-group")
            .children(rows))
    }

    pub fn workspace_policies(&mut self) -> crate::config::Result<Element> {
        let rules = path("compositor.output.display");
        let mut entries = vec![
            Element::heading(43, "Workspaces per display", HeadingLevel::H2),
            crate::text(
                44,
                "Changes to switching mode and per-display workspace policies take effect when you start a new Knave session.",
            ),
        ];
        entries.push(
            crate::footer_button(
                crate::OPEN_DISPLAY_RULES,
                "Manage display rules",
                ButtonVariant::Secondary,
            )
            .layout(Layout::new().width(Length::Auto).min_width(200.0)),
        );
        if let Some(items) = get(self.draft, &rules).and_then(Value::as_array) {
            let synchronized = get(self.draft, &path("compositor.workspace.mode"))
                .and_then(Value::as_str)
                == Some("synchronized");
            for (index, rule) in items.iter().enumerate() {
                let policy = rule.get("workspaces");
                if synchronized && policy.is_none() {
                    continue;
                }
                let item = child(&rules, Part::Index(index));
                let name = child(&item, Part::Key("name".into()));
                let label = self
                    .edits
                    .get(&name)
                    .map(|edit| edit.text.as_str())
                    .or_else(|| rule.get("name").and_then(Value::as_str))
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or("New display rule");
                let policy = self.field(
                    &child(&item, Part::Key("workspaces".into())),
                    "Workspace policy",
                    policy,
                    true,
                )?;
                entries.push(
                    Element::new(id(&item, "workspace-policy"), Widget::Panel)
                        .class("monitor-map")
                        .layout(Layout::new().padding(10.0))
                        .children(vec![
                            Element::heading(
                                id(&item, "workspace-display"),
                                label,
                                HeadingLevel::H3,
                            ),
                            policy,
                        ]),
                );
            }
        }

        Ok(Element::new(42, Widget::Panel)
            .class("settings-group")
            .children(entries))
    }

    fn register(&mut self, id: u64, op: Op) -> u64 {
        self.actions.insert(ElementId(id), op);
        id
    }

    fn field(
        &mut self,
        path: &[Part],
        name: &str,
        value: Option<&Value>,
        open: bool,
    ) -> crate::config::Result<Element> {
        let key = schema_key(path);
        let control = id(path, "control");
        let optional = optional_kind(&key);
        let workspace_options =
            || {
                let mode = get(self.draft, &self::path("compositor.workspace.mode"))
                    .and_then(Value::as_str);
                let count = if matches!(mode, Some("synchronized" | "globally_unique")) {
                    10
                } else {
                    get(self.draft, &self::path("compositor.workspace.predefined"))
                        .and_then(Value::as_integer)
                        .unwrap_or(1)
                        .clamp(1, 10)
                };
                std::iter::once(("Use default workspace".into(), None))
                    .chain((1..=count).map(|number| {
                        (format!("Workspace {number}"), Some(Value::Integer(number)))
                    }))
                    .collect()
            };
        let options = if key == "compositor.bind.*.args.*"
            && screenshot_args(self.draft, &path[..path.len() - 1])
        {
            match path.last() {
                Some(Part::Index(0)) => Some(string_choices(&[
                    ("Region", "region"),
                    ("Output", "output"),
                    ("Window", "window"),
                ])),
                Some(Part::Index(1)) => Some(string_choices(&[
                    ("Save to Pictures", "save"),
                    ("Copy to clipboard", "clipboard"),
                ])),
                _ => None,
            }
        } else if key.ends_with(".workspace") && key.starts_with("compositor.window_rules.") {
            Some(workspace_options())
        } else if key == "compositor.device.*.name"
            && let Some(devices) = self.devices
            && !devices.is_empty()
        {
            Some(device_choices(devices, value.and_then(Value::as_str)))
        } else {
            let mut options = choices(&key, optional.as_ref());
            if key == "compositor.gesture.bind.*.action" {
                let vertical = get(self.draft, &path[..path.len() - 1])
                    .and_then(|v| v.get("direction"))
                    .and_then(Value::as_str)
                    == Some("vertical");
                let invalid = if vertical { "workspace" } else { "overview" };
                if let Some(items) = &mut options {
                    items.retain(|(_, value)| {
                        value.as_ref().and_then(Value::as_str) != Some(invalid)
                    });
                }
            }
            options
        };
        if let Some(options) = options {
            let selected = options
                .iter()
                .position(|(_, option)| option.as_ref() == value);
            let items = options
                .iter()
                .enumerate()
                .map(|(i, (name, _))| MenuItem::option(i as u64, name))
                .collect();
            self.register(
                control,
                Op::Choose(path.to_vec(), options.into_iter().map(|(_, v)| v).collect()),
            );
            // knave-ui sizes a dropdown menu to its trigger, so long device names need the
            // full row width instead of the grid's value column.
            let row = if key == "compositor.device.*.name" {
                stacked_row
            } else {
                row
            };
            return Ok(row(
                path,
                name,
                Element::new(
                    control,
                    Widget::Dropdown {
                        label: value
                            .and_then(Value::as_str)
                            .filter(|label| !label.is_empty())
                            .unwrap_or("Choose")
                            .into(),
                        items,
                        selected: selected.map(|i| i as u64),
                    },
                ),
            ));
        }

        if key == "compositor.output.display.*.position" {
            let display = self
                .edits
                .get(path)
                .map(|edit| edit.text.clone())
                .unwrap_or_else(|| format_position(value));
            self.register(control, Op::Edit(path.to_vec(), FieldKind::Position, true));
            return Ok(row(
                path,
                &format!("{name} (optional)"),
                Element::new(control, Widget::TextInput(TextEdit::new(display)?)),
            ));
        }

        if key == "compositor.output.display.*.workspaces.ids" {
            let display = self
                .edits
                .get(path)
                .map(|edit| edit.text.clone())
                .unwrap_or_else(|| format_workspace_ids(value));
            self.register(
                control,
                Op::Edit(path.to_vec(), FieldKind::WorkspaceIds, true),
            );
            return Ok(row(
                path,
                &format!("{name} (optional)"),
                Element::new(control, Widget::TextInput(TextEdit::new(display)?)),
            ));
        }

        if key == "compositor.output.display.*.workspaces" {
            let mode =
                get(self.draft, &self::path("compositor.workspace.mode")).and_then(Value::as_str);
            let mut elements = Vec::new();
            if mode == Some("synchronized") {
                elements.push(Element::new(id(path, "inactive"), Widget::Text(
                    "Per-display workspace settings are inactive while displays switch together.".into()
                )));
            }
            match value.and_then(Value::as_table) {
                Some(table) => {
                    self.register(
                        control,
                        Op::ToggleTable(path.to_vec(), Value::Table(Table::new())),
                    );
                    elements.push(row(
                        path,
                        "Customize workspaces for this display",
                        Element::new(
                            control,
                            Widget::Toggle {
                                label: String::new(),
                                checked: true,
                            },
                        ),
                    ));
                    elements.extend(self.table(path, table)?);
                    if mode == Some("globally_unique") {
                        elements.push(Element::new(id(path, "id-help"), Widget::Text(
                            "Leave IDs blank to assign them automatically. Enter up to the starting workspace count.".into()
                        )));
                    } else if table
                        .get("ids")
                        .and_then(Value::as_array)
                        .is_some_and(|ids| !ids.is_empty())
                    {
                        elements.push(Element::new(
                            id(path, "id-help"),
                            Widget::Text(
                                "Clear the reserved IDs to save this switching mode.".into(),
                            ),
                        ));
                    }
                }
                None if mode == Some("synchronized") => {}
                None => {
                    let count = get(self.draft, &self::path("compositor.workspace.predefined"))
                        .and_then(Value::as_integer)
                        .unwrap_or(1)
                        .clamp(1, 4095);
                    let default_table = Value::Table(Table::from_iter([
                        ("count".into(), Value::Integer(count)),
                        ("dynamic".into(), Value::Boolean(true)),
                    ]));
                    self.register(control, Op::ToggleTable(path.to_vec(), default_table));
                    elements.push(row(
                        path,
                        "Customize workspaces for this display",
                        Element::new(
                            control,
                            Widget::Toggle {
                                label: String::new(),
                                checked: false,
                            },
                        ),
                    ));
                }
            }
            return Ok(Element::new(id(path, "group"), Widget::Panel)
                .class("settings-details")
                .children(elements));
        }

        match value.or(optional.as_ref()) {
            Some(Value::Boolean(checked)) => {
                self.register(control, Op::Toggle(path.to_vec()));
                Ok(row(
                    path,
                    name,
                    Element::new(
                        control,
                        if key.starts_with("compositor.device.") {
                            Widget::Checkbox {
                                label: String::new(),
                                checked: *checked,
                            }
                        } else {
                            Widget::Toggle {
                                label: String::new(),
                                checked: *checked,
                            }
                        },
                    ),
                ))
            }
            Some(Value::Table(table)) => {
                let expanded = open || self.expanded.contains(path);
                let mut elements = Vec::new();
                if open {
                    elements.push(Element::heading(control, name, HeadingLevel::H2));
                } else {
                    self.register(control, Op::Expand(path.to_vec()));
                    elements.push(Element::new(
                        control,
                        Widget::Selectable {
                            label: format!("{}  {name}", if expanded { "▾" } else { "▸" }),
                            selected: expanded,
                        },
                    ));
                }
                if expanded {
                    elements.extend(self.table(path, table)?);
                }
                Ok(Element::new(id(path, "group"), Widget::Panel)
                    .class(if open {
                        "settings-group"
                    } else {
                        "settings-details"
                    })
                    .children(elements))
            }
            Some(Value::Array(items)) => self.list(path, name, items),
            Some(kind @ (Value::Integer(_) | Value::Float(_) | Value::String(_))) => {
                let display = self
                    .edits
                    .get(path)
                    .map(|edit| edit.text.clone())
                    .unwrap_or_else(|| match value {
                        Some(Value::String(text)) => text.clone(),
                        Some(value) => value.to_string(),
                        None => String::new(),
                    });
                self.register(
                    control,
                    Op::Edit(
                        path.to_vec(),
                        FieldKind::Value(kind.clone()),
                        optional.is_some(),
                    ),
                );
                let caption = if optional.is_some() && key != "appearance.theme.theme" {
                    format!("{name} (optional)")
                } else {
                    name.into()
                };
                let mut input = Element::new(control, Widget::TextInput(TextEdit::new(display)?));
                if matches!(
                    key.as_str(),
                    "compositor.window_rules.application.*.app_id"
                        | "compositor.window_rules.rule.*.match.app_id"
                ) {
                    let browse = self.register(
                        id(path, "browse"),
                        Op::Pick(crate::apps::List::Rules, Some(path.to_vec())),
                    );
                    input = Element::new(id(path, "app-field"), Widget::Panel)
                        .class("settings-row")
                        .layout(Layout::new().flow(Flow::Row))
                        .children(vec![
                            input,
                            crate::footer_button(browse, "Choose app…", ButtonVariant::Secondary),
                        ]);
                }
                let field = row(path, &caption, input);
                if let Some(picker) = self.display_picker(path, &key) {
                    return Ok(Element::new(id(path, "with-picker"), Widget::Panel)
                        .class("settings-row")
                        .children(vec![field, picker]));
                }
                Ok(field)
            }
            _ => Ok(Element::new(control, Widget::Text(name.into()))),
        }
    }

    fn display_picker(&mut self, field: &[Part], key: &str) -> Option<Element> {
        let (label, choices) = match key {
            "compositor.output.display.*.name" => (
                "Choose connected display",
                self.displays
                    .iter()
                    .filter(|display| !display.name.is_empty())
                    .map(|display| (display.name.clone(), Some(display.name.clone().into())))
                    .collect::<Vec<_>>(),
            ),
            "compositor.output.display.*.mode" => {
                let connector = child(&field[..field.len() - 1], Part::Key("name".into()));
                let name = self
                    .edits
                    .get(&connector)
                    .map(|edit| edit.text.trim())
                    .or_else(|| get(self.draft, &connector).and_then(Value::as_str))?;
                let display = self
                    .displays
                    .iter()
                    .find(|display| display.name.eq_ignore_ascii_case(name))?;
                let mut choices = vec![("Inherit mode".into(), None)];
                choices.extend(
                    display
                        .modes
                        .iter()
                        .map(|mode| (mode.label(), Some(mode.selector().into()))),
                );
                ("Choose advertised mode", choices)
            }
            _ => return None,
        };
        if choices.is_empty() {
            return None;
        }
        let items = choices
            .iter()
            .enumerate()
            .map(|(index, (caption, _))| MenuItem::option(index as u64, caption))
            .collect();
        let control = self.register(
            id(field, "picker"),
            Op::Choose(
                field.to_vec(),
                choices.into_iter().map(|(_, value)| value).collect(),
            ),
        );
        Some(
            Element::new(
                control,
                Widget::Dropdown {
                    label: label.into(),
                    items,
                    selected: None,
                },
            )
            .layout(Layout::new().max_width(280.0)),
        )
    }

    fn table(&mut self, path: &[Part], table: &Table) -> crate::config::Result<Vec<Element>> {
        let key = schema_key(path);
        let optional = optional_keys(&key);
        let mut keys = table.keys().map(String::as_str).collect::<Vec<_>>();
        keys.extend(
            optional
                .iter()
                .copied()
                .filter(|name| !table.contains_key(*name)),
        );
        let order: &[&str] = match key.as_str() {
            "compositor.appearance.border.radius" => {
                &["top_left", "top_right", "bottom_right", "bottom_left"]
            }
            "compositor.appearance.border.width"
            | "compositor.appearance.gaps.inner"
            | "compositor.appearance.gaps.outer"
            | "compositor.appearance.focused.border_color"
            | "compositor.appearance.unfocused.border_color" => &["top", "right", "bottom", "left"],
            "appearance.theme" => &["mode", "chroma", "contrast", "theme"],
            "compositor.output.display.*" => &[
                "name",
                "mode",
                "vrr",
                "transform",
                "scale",
                "position",
                "workspaces",
            ],
            "compositor.output.display.*.workspaces" => &["count", "dynamic", "ids"],
            "compositor.workspace" => &["mode", "predefined", "skip_empty"],
            _ => &[],
        };
        keys.sort_by_key(|name| {
            order
                .iter()
                .position(|field| field == name)
                .unwrap_or(order.len())
        });
        let mut result = Vec::new();
        for name in keys {
            if key == "compositor.output.display.*.workspaces" && name == "ids" {
                let mode = get(self.draft, &self::path("compositor.workspace.mode"))
                    .and_then(Value::as_str);
                let has_ids = table
                    .get("ids")
                    .and_then(Value::as_array)
                    .is_some_and(|items| !items.is_empty());
                if mode != Some("globally_unique") && !has_ids {
                    continue;
                }
            }
            let path = child(path, Part::Key(name.into()));
            let caption = if key == "notifications.app" {
                name.to_string()
            } else {
                label(&path)
            };
            let show_group =
                key == "compositor.window_rules.rule.*" && matches!(name, "match" | "set");
            let mut field = self.field(&path, &caption, table.get(name), show_group)?;
            if key == "notifications.app" && self.expanded.contains(&path) {
                let button = self.register(id(&path, "remove"), Op::Remove(path.clone()));
                field.children.push(Element::action_button(
                    button,
                    "Remove policy",
                    ButtonVariant::Destructive,
                ));
            }
            result.push(field);
        }
        Ok(result)
    }

    fn indicators(&mut self, group: &[Part], items: &[Value]) -> Element {
        let mut rows = Vec::new();
        let mut names = items.iter().filter_map(Value::as_str).collect::<Vec<_>>();
        for name in [
            "network",
            "volume",
            "bluetooth",
            "battery",
            "brightness",
            "microphone",
        ] {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        for (index, name) in names.into_iter().enumerate() {
            let item = child(group, Part::Key(name.into()));
            let button = self.register(id(&item, "check"), Op::Indicator(name.into()));
            let mut controls = vec![crate::text(id(&item, "label"), title(name))];
            if index < items.len() && items.len() > 1 {
                for (label, to) in [
                    ("↑", index.checked_sub(1)),
                    ("↓", (index + 1 < items.len()).then_some(index + 1)),
                ] {
                    if let Some(to) = to {
                        let b =
                            self.register(id(&item, label), Op::Move(group.to_vec(), index, to));
                        controls.push(
                            Element::action_button(b, label, ButtonVariant::Ghost)
                                .layout(Layout::new().width(Length::Px(34.))),
                        );
                    }
                }
            }
            controls.push(
                Element::new(
                    button,
                    Widget::Checkbox {
                        label: String::new(),
                        checked: index < items.len(),
                    },
                )
                .semantics(Semantics::new().name(format!("Show {}", title(name))))
                .layout(Layout::new().width(Length::Px(34.))),
            );
            rows.push(
                Element::new(id(&item, "row"), Widget::Panel)
                    .class("settings-row")
                    .layout(Layout::new().flow(Flow::Row).align(Align::Center))
                    .children(controls),
            );
        }
        crate::card(76_300, "Icons in System", rows)
    }

    fn list(
        &mut self,
        path: &[Part],
        name: &str,
        items: &[Value],
    ) -> crate::config::Result<Element> {
        let key = schema_key(path);
        let add_label = match key.as_str() {
            "compositor.window_rules.application" => "Add by window ID",
            "compositor.window_rules.rule" => "Add window rule",
            "compositor.device" => "Add rule",
            "compositor.output.display" => "Add rule",
            "compositor.bind" => "Add shortcut",
            "compositor.gesture.bind" => "Add gesture",
            "compositor.bind.*.args" => "Add argument",
            _ => "Add",
        };
        if key == INDICATORS {
            return Ok(self.indicators(path, items));
        }
        let mut children = vec![Element::heading(
            id(path, "heading"),
            name,
            HeadingLevel::H2,
        )];
        if key == "compositor.bind.*.args" && screenshot_args(self.draft, path) && items.len() == 2
        {
            for (i, label) in ["Capture mode", "Destination"].into_iter().enumerate() {
                children.push(self.field(
                    &child(path, Part::Index(i)),
                    label,
                    Some(&items[i]),
                    false,
                )?);
            }
            return Ok(Element::new(id(path, "list"), Widget::Panel)
                .class("settings-group")
                .children(children));
        }
        if key == "compositor.bind.*.args" {
            let dispatch = binding_dispatch(self.draft, path);
            let (label, options) = match dispatch {
                Some("set-master-position") => (
                    "Master position",
                    crate::layout::POSITIONS
                        .iter()
                        .map(|(position, label)| (*label, position.as_str()))
                        .collect::<Vec<_>>(),
                ),
                Some("cycle-master-position") => (
                    "Cycle direction",
                    vec![("Next", "next"), ("Previous", "previous")],
                ),
                _ => ("", Vec::new()),
            };
            if !options.is_empty() {
                let selected = match items {
                    [] if dispatch == Some("cycle-master-position") => Some(0),
                    [arg] => options
                        .iter()
                        .position(|(_, value)| arg.as_str() == Some(value)),
                    _ => None,
                };
                let menu = options
                    .iter()
                    .enumerate()
                    .map(|(index, (label, _))| MenuItem::option(index as u64, *label))
                    .collect();
                let control = self.register(
                    id(path, "control"),
                    Op::Choose(
                        path.to_vec(),
                        options
                            .into_iter()
                            .map(|(_, arg)| Some(Value::Array(vec![arg.into()])))
                            .collect(),
                    ),
                );
                return Ok(row(
                    path,
                    label,
                    Element::new(
                        control,
                        Widget::Dropdown {
                            label: "Choose".into(),
                            items: menu,
                            selected: selected.map(|index| index as u64),
                        },
                    ),
                ));
            }
        }
        let mut add_buttons = Vec::new();
        if key == "compositor.window_rules.application" {
            let choose =
                self.register(id(path, "choose"), Op::Pick(crate::apps::List::Rules, None));
            add_buttons.push(crate::footer_button(
                choose,
                "Choose app",
                ButtonVariant::Primary,
            ));
        }
        if key == "compositor.device"
            && let Some(devices) = self.devices
        {
            let devices: Vec<_> = devices
                .iter()
                .filter(|name| {
                    !items
                        .iter()
                        .any(|item| item.get("name").and_then(Value::as_str) == Some(name.as_str()))
                })
                .cloned()
                .collect();
            if !devices.is_empty() {
                let menu = devices
                    .iter()
                    .enumerate()
                    .map(|(index, name)| MenuItem::option(index as u64, name))
                    .collect();
                let add = self.register(id(path, "detected-device"), Op::AddDevice(devices));
                add_buttons.push(Element::new(
                    add,
                    Widget::Dropdown {
                        label: "Add rule · choose device".into(),
                        items: menu,
                        selected: None,
                    },
                ));
            }
        }
        {
            let value = list_item(&key)?;
            let add = self.register(id(path, "add"), Op::Add(path.to_vec(), value));
            add_buttons.push(crate::footer_button(
                add,
                if key == "compositor.device" {
                    "Add pattern…"
                } else {
                    add_label
                },
                ButtonVariant::Secondary,
            ));
        }
        let mut header = vec![children.remove(0)];
        header.extend(add_buttons);
        children.push(
            Element::new(id(path, "add-buttons"), Widget::Panel)
                .class("plain")
                .layout(Layout::new().flow(Flow::Row).align(Align::Center))
                .children(header),
        );
        if items.is_empty() {
            children.push(Element::new(
                id(path, "empty"),
                Widget::Text(if key == "compositor.output.display" {
                    "No rules yet. Displays use their preferred mode and the default arrangement."
                } else { "No entries yet." }.into()),
            ));
        }
        let is_rule = key.starts_with("compositor.window_rules.");
        for position in 0..items.len() {
            // Newly added rules appear at the top while Knave retains its configured precedence.
            let index = if is_rule {
                items.len() - position - 1
            } else {
                position
            };
            let value = &items[index];
            let item = child(path, Part::Index(index));
            let raw_label = ["keys", "name", "app_id"].iter().find_map(|key| {
                let field = child(&item, Part::Key((*key).into()));
                self.edits
                    .get(&field)
                    .map(|edit| edit.text.as_str())
                    .or_else(|| value.get(*key).and_then(Value::as_str))
                    .filter(|name| !name.is_empty())
            });
            let display = match key.as_str() {
                "compositor.window_rules.application" => {
                    let name = raw_label
                        .map(|id| crate::apps::matches(self.catalog, id).unwrap_or(id))
                        .unwrap_or("New application rule");
                    let workspace = value.get("workspace").and_then(Value::as_integer);
                    workspace
                        .map(|number| format!("{name} · Workspace {number}"))
                        .unwrap_or_else(|| name.into())
                }
                "compositor.window_rules.rule" => raw_label
                    .or_else(|| {
                        value.get("match").and_then(|v| {
                            ["app_id", "title_contains", "title_regex"]
                                .iter()
                                .find_map(|key| v.get(*key)?.as_str())
                        })
                    })
                    .unwrap_or("Window rule")
                    .into(),
                "compositor.bind" => {
                    let chord = raw_label.unwrap_or("New shortcut");
                    value
                        .get("dispatch")
                        .and_then(Value::as_str)
                        .map(|action| format!("{chord} · {}", title(action)))
                        .unwrap_or_else(|| chord.into())
                }
                "compositor.bind.*.args" => format!("Argument {}", index + 1),
                "compositor.output.display" => raw_label.unwrap_or("New display rule").into(),
                _ => raw_label
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("Item {}", index + 1)),
            };
            let ordered = !is_rule && key != "compositor.bind";
            let buttons = list_buttons(self.actions, path, index, items.len(), ordered, "Remove");
            let mut field = self.field(&item, &display, Some(value), false)?;
            if value.is_table() {
                let header = field.children.remove(0);
                let controls = std::iter::once(header).chain(buttons).collect();
                field.children.insert(
                    0,
                    Element::new(id(&item, "actions"), Widget::Panel)
                        .class("app-row")
                        .layout(Layout::new().flow(Flow::Row).align(Align::Center))
                        .children(controls),
                );
                children.push(field);
            } else {
                children.push(
                    Element::new(id(&item, "actions"), Widget::Panel)
                        .class("app-row")
                        .layout(Layout::new().flow(Flow::Row).align(Align::Center))
                        .children(std::iter::once(field).chain(buttons).collect()),
                );
            }
        }

        Ok(Element::new(id(path, "list"), Widget::Panel)
            .class("settings-group")
            .children(children))
    }
}

pub fn list_buttons(
    actions: &mut HashMap<ElementId, Op>,
    path: &[Part],
    index: usize,
    count: usize,
    ordered: bool,
    remove_label: &str,
) -> Vec<Element> {
    let item = child(path, Part::Index(index));
    let mut buttons = Vec::new();
    for (role, target, label) in [
        ("up", index.checked_sub(1), "Up"),
        ("down", (index + 1 < count).then_some(index + 1), "Down"),
    ] {
        if ordered && count > 1 {
            let button = id(&item, role);
            if let Some(target) = target {
                actions.insert(ElementId(button), Op::Move(path.to_vec(), index, target));
            }
            let mut control = crate::small_button(button, label, ButtonVariant::Secondary);
            control.enabled = target.is_some();
            buttons.push(control);
        }
    }
    let remove = id(&item, "remove");
    actions.insert(ElementId(remove), Op::Remove(item));
    buttons.push(crate::small_button(
        remove,
        remove_label,
        ButtonVariant::Ghost,
    ));
    buttons
}

pub fn row(path: &[Part], label: &str, mut control: Element) -> Element {
    control.semantics.name = Some(label.to_owned());
    let width = match &control.widget {
        Widget::Toggle { .. } => 48.,
        Widget::Checkbox { .. } => 34.,
        Widget::Dropdown { items, .. } => (items
            .iter()
            .map(|i| match i {
                MenuItem::Option { label, .. } => label.len(),
                _ => 0,
            })
            .max()
            .unwrap_or(0) as f32
            * 8.5
            + 54.)
            .clamp(100., 340.),
        Widget::TextInput(_) => {
            if matches!(
                schema_key(path).as_str(),
                "shell.bar.height"
                    | "quick_settings.charge_limit"
                    | "compositor.workspace.predefined"
                    | "notifications.max_banner_outputs"
                    | "notifications.history_days"
                    | "notifications.history_limit"
                    | "notifications.banner_timeout_ms"
                    | "notifications.max_banners"
                    | "compositor.scale"
                    | "shell.bar.tray.max_visible"
                    | "compositor.idle_lock_seconds"
                    | "compositor.locked_power_off_seconds"
                    | "compositor.keyboard.repeat_rate"
                    | "compositor.keyboard.repeat_delay_ms"
            ) {
                96.
            } else {
                220.
            }
        }
        Widget::Panel => 390.,
        Widget::Slider(_) => 300.,
        _ => 188.,
    };
    let hint = match schema_key(path).as_str() {
        "appearance.theme.theme" => Some("Leave blank to use the built-in theme."),
        "compositor.idle_lock_seconds" | "compositor.locked_power_off_seconds" => {
            Some("Seconds. Use 0 to disable.")
        }
        "portal.reduced_motion" => Some("Applies to supported apps and workspace transitions."),
        "shell.bar.autohide" => Some("Move the pointer to the selected edge to reveal it."),
        _ => None,
    };
    let mut caption = crate::text(id(path, "label"), label);
    if let Some(hint) = hint {
        caption = Element::new(id(path, "legend"), Widget::Panel)
            .class("plain")
            .layout(Layout::new().gap(2.))
            .children(vec![
                caption,
                crate::text(id(path, "hint"), hint).class("muted"),
            ]);
    }
    Element::new(id(path, "row"), Widget::Panel)
        .class("settings-row")
        .layout(Layout::new().flow(Flow::Row).align(Align::Center))
        .children(vec![
            caption,
            Element::new(id(path, "value-cell"), Widget::Panel)
                .class("plain")
                .layout(Layout::new().width(Length::Px(width)))
                .children(vec![control]),
        ])
}

fn stacked_row(path: &[Part], label: &str, control: Element) -> Element {
    Element::new(id(path, "row"), Widget::Panel)
        .class("settings-row")
        .layout(Layout::new().gap(4.0))
        .children(vec![
            Element::new(id(path, "label"), Widget::Text(label.into())).class("settings-label"),
            control,
        ])
}

fn label(path: &[Part]) -> String {
    let key = schema_key(path);
    match key.as_str() {
        "compositor.idle_lock_seconds" => "Lock after inactivity".into(),
        "compositor.locked_power_off_seconds" => "Turn displays off while locked".into(),
        "compositor.keyboard.repeat_rate" => "Repeat rate (0–200 keys/s, 0 disables)".into(),
        "compositor.keyboard.repeat_delay_ms" => "Repeat delay (0–5000 ms)".into(),
        "shell.bar.clock.format" => "Clock format".into(),
        "shell.bar.workspaces.show" => "Show workspaces".into(),
        "portal.enabled" => "Enable desktop portal at login".into(),
        "shell.bar.outputs" => "Show on displays".into(),
        "shell.bar.autohide" => "Automatically hide the bar".into(),
        "shell.bar.height" => "Height (24–64 px)".into(),
        "shell.bar.tray.max_visible" => "Visible tray icons (0–32)".into(),
        "shell.bar.system.items" => "System indicators".into(),
        "appearance.theme.chroma" => "Color".into(),
        "appearance.theme.theme" => "Custom theme".into(),
        "compositor.keyboard.layout" => "Keyboard layout".into(),
        "compositor.keyboard.variant" => "Key arrangement".into(),
        "portal.reduced_motion" => "Reduce motion".into(),
        "quick_settings.charge_limit" => "Charge limit (%)".into(),
        "compositor.scale" => "Scale (1–4)".into(),
        "compositor.output" => "Displays & arrangement".into(),
        "compositor.output.mirror" => "Mirror primary display".into(),
        "compositor.output.layout" => "Default arrangement".into(),
        "compositor.output.display" => "Display rules".into(),
        "compositor.output.display.*.name" => "Connector or pattern".into(),
        "compositor.output.display.*.mode" => "Resolution and refresh (e.g. 1920x1080@60)".into(),
        "compositor.output.display.*.vrr" => "Variable refresh rate (VRR)".into(),
        "compositor.output.display.*.transform" => "Rotation & flip".into(),
        "compositor.output.display.*.scale" => "Scale (1–4)".into(),
        "compositor.output.display.*.position" => "Logical position (x, y)".into(),
        "compositor.output.display.*.workspaces" => "Workspace policy".into(),
        "compositor.output.display.*.workspaces.count" => {
            "Starting workspace count (1–4095)".into()
        }
        "compositor.output.display.*.workspaces.dynamic" => "Grow workspaces dynamically".into(),
        "compositor.output.display.*.workspaces.ids" => {
            "Reserved workspace IDs (comma-separated)".into()
        }
        "compositor.modkey" => "Primary modifier (MOD)".into(),
        "compositor.bind" => "Custom bindings".into(),
        "compositor.gesture.bind" => "Custom gesture bindings".into(),
        "compositor.device" => "Device rules".into(),
        "compositor.bind.*.keys" => "Keys (e.g. MOD+SHIFT+Q)".into(),
        "compositor.bind.*.dispatch" => "Action".into(),
        "compositor.bind.*.args" => "Action arguments".into(),
        "session.startup.*.command" => "Command".into(),
        "compositor.workspace" => "Switching & navigation".into(),
        "compositor.workspace.mode" => "Multi-monitor workspace mode".into(),
        "compositor.workspace.predefined" => "Default starting count (1–4095)".into(),
        "compositor.workspace.skip_empty" => "Skip empty workspaces".into(),
        "updates" => "Software updates".into(),
        "updates.check" => "Check for updates automatically".into(),
        "compositor.window_rules.application" => "App-wide rules".into(),
        "compositor.window_rules.application.*.app_id"
        | "compositor.window_rules.rule.*.match.app_id" => "Window app ID".into(),
        "compositor.window_rules.rule.*.match" => "Match windows by".into(),
        "compositor.window_rules.rule.*.set" => "Apply these settings".into(),
        "compositor.appearance.border.width" => "Border thickness (px)".into(),
        "compositor.appearance.border.radius" => "Corner radius (px)".into(),
        "compositor.appearance.gaps.inner" => "Gaps between tiled windows (px per side)".into(),
        "compositor.appearance.gaps.outer" => "Additional gaps at the screen edge (px)".into(),
        "compositor.switch_to_new_window_workspace" => {
            "Follow new windows to their assigned workspace".into()
        }
        "compositor.titlebar.enabled" => "Show server-side window titlebars".into(),
        "session.window_controls" => "GTK window action buttons".into(),
        "compositor.focus_cycle_order" => "Window switching order".into(),
        "compositor.window_rules.rule" => "Specific window rules".into(),
        "notifications.app" => "Application policies".into(),
        "notifications.banner_monitor" => "Show banners on".into(),
        "notifications.banner_outputs" => "Matching outputs (supports * and ?)".into(),
        "notifications.max_banner_outputs" => "Maximum displays showing banners".into(),
        "quick_settings.night_light.start" => "Start (minutes after midnight)".into(),
        "quick_settings.night_light.end" => "End (minutes after midnight)".into(),
        "quick_settings.night_light.temperature" => "Color temperature (K)".into(),
        _ => path
            .last()
            .and_then(|part| match part {
                Part::Key(key) => Some(title(key)),
                Part::Index(_) => None,
            })
            .unwrap_or_else(|| "Item".into()),
    }
}

fn optional_keys(key: &str) -> &'static [&'static str] {
    match key {
        "appearance.theme" => &["theme"],
        "compositor.output" => &["display"],
        "compositor.output.display.*" => &[
            "mode",
            "vrr",
            "transform",
            "scale",
            "position",
            "workspaces",
        ],
        "compositor.output.display.*.workspaces" => &["ids"],
        "compositor.device.*" => &[
            "enabled",
            "tap_to_click",
            "tap_and_drag",
            "drag_lock",
            "natural_scroll",
            "disable_while_typing",
            "middle_emulation",
            "left_handed",
            "sensitivity",
            "accel_profile",
            "scroll_method",
            "scroll_button",
            "click_method",
        ],
        "compositor.window_rules.application.*" | "compositor.window_rules.rule.*.set" => {
            &["placement", "center", "stay_on_top", "workspace"]
        }
        "compositor.window_rules.rule.*" => &["name"],
        "compositor.window_rules.rule.*.match" => &["app_id", "title_contains", "title_regex"],
        "quick_settings" => &["charge_limit"],
        "quick_settings.night_light" => &["start", "end"],
        "notifications" => &["banner_outputs", "max_banner_outputs"],
        _ => &[],
    }
}

fn optional_kind(key: &str) -> Option<Value> {
    let (parent, name) = key.rsplit_once('.')?;
    if !optional_keys(parent).contains(&name) {
        return None;
    }
    Some(match name {
        "charge_limit" | "start" | "end" | "scroll_button" | "workspace" | "max_banner_outputs" => {
            Value::Integer(0)
        }
        "sensitivity" | "scale" => Value::Float(0.0),
        "display" | "position" | "ids" | "banner_outputs" => Value::Array(Vec::new()),
        "enabled"
        | "tap_to_click"
        | "tap_and_drag"
        | "drag_lock"
        | "natural_scroll"
        | "disable_while_typing"
        | "middle_emulation"
        | "left_handed"
        | "center"
        | "stay_on_top" => Value::Boolean(false),
        _ => Value::String(String::new()),
    })
}

fn screenshot_args(draft: &Value, path: &[Part]) -> bool {
    binding_dispatch(draft, path) == Some("screenshot")
}

fn binding_dispatch<'a>(draft: &'a Value, path: &[Part]) -> Option<&'a str> {
    get(draft, &path[..path.len() - 1])
        .and_then(|v| v.get("dispatch"))
        .and_then(Value::as_str)
}

/// Keeps a configured name that is not connected, such as a `*` pattern, selectable.
fn device_choices(devices: &[String], current: Option<&str>) -> Vec<(String, Option<Value>)> {
    let current = current.filter(|name| !name.is_empty() && !devices.iter().any(|d| d == name));
    current
        .map(|name| (format!("{name} (not connected)"), Some(name.into())))
        .into_iter()
        .chain(
            devices
                .iter()
                .map(|name| (name.clone(), Some(name.as_str().into()))),
        )
        .collect()
}

fn string_choices(items: &[(&str, &str)]) -> Vec<(String, Option<Value>)> {
    items
        .iter()
        .map(|&(label, value)| (label.into(), Some(value.into())))
        .collect()
}

fn choices(key: &str, optional: Option<&Value>) -> Option<Vec<(String, Option<Value>)>> {
    let values: &[&str] = match key {
        "notifications.banner_monitor" => &["primary", "focused", "all", "outputs"],
        "appearance.theme.mode" => &["system", "dark", "light"],
        "appearance.theme.contrast" => &["standard", "high"],
        "appearance.theme.chroma" => &["full-color", "monochrome"],
        "shell.bar.position" => &["top", "bottom"],
        "shell.bar.outputs" => &["all", "primary"],
        "shell.bar.clock.format" => &[
            "auto",
            "short_24",
            "short_12",
            "date_time_24",
            "date_time_12",
        ],
        "shell.bar.workspaces.show" => &["all", "occupied", "active_only"],
        "shell.wallpaper.fit" => &["cover", "contain", "stretch"],
        "compositor.focus_cycle_order" => {
            return Some(vec![
                ("Layout order".into(), Some(Value::String("layout".into()))),
                (
                    "Most recently used".into(),
                    Some(Value::String("mru".into())),
                ),
            ]);
        }
        "compositor.output.layout" => &["horizontal", "vertical"],
        "compositor.output.display.*.vrr" => &["off", "on", "fullscreen"],
        "compositor.output.display.*.transform" => {
            let mut items = vec![("Inherit".into(), None)];
            items.extend(string_choices(&[
                ("Normal", "normal"),
                ("90°", "90"),
                ("180°", "180"),
                ("270°", "270"),
                ("Flipped", "flipped"),
                ("Flipped 90°", "flipped-90"),
                ("Flipped 180°", "flipped-180"),
                ("Flipped 270°", "flipped-270"),
            ]));
            return Some(items);
        }
        "compositor.workspace.mode" => {
            return Some(string_choices(&[
                ("Independent per monitor", "independent"),
                ("Synchronized across monitors", "synchronized"),
                ("Globally unique IDs", "globally_unique"),
            ]));
        }
        "compositor.modkey" => &["Super", "Alt"],
        "compositor.device.*.accel_profile" => &["adaptive", "flat"],
        "compositor.device.*.scroll_method" => {
            &["no_scroll", "two_finger", "edge", "on_button_down"]
        }
        "compositor.device.*.click_method" => &["button_areas", "clickfinger"],
        "compositor.bind.*.dispatch" => &[
            "close",
            "cycle-master-position",
            "exec",
            "focus-down",
            "focus-left",
            "focus-next",
            "focus-next-monitor",
            "focus-previous",
            "focus-previous-monitor",
            "focus-right",
            "focus-up",
            "last-workspace",
            "lock",
            "maximize",
            "minimize",
            "move-down",
            "move-left",
            "move-right",
            "move-to-next-monitor",
            "move-to-previous-monitor",
            "move-to-workspace",
            "move-up",
            "move-window",
            "next-workspace",
            "previous-workspace",
            "promote-master",
            "quit",
            "reload",
            "reset-layout",
            "reset-master",
            "resize-master",
            "resize-window",
            "restore-minimized",
            "screenshot",
            "set-master-position",
            "toggle-floating",
            "toggle-maximize",
            "toggle-overview",
            "unmaximize",
            "workspace",
        ],
        "compositor.gesture.bind.*.direction" => &["horizontal", "vertical"],
        "compositor.gesture.bind.*.action" => &["workspace", "overview", "none"],
        "compositor.window_rules.application.*.placement"
        | "compositor.window_rules.rule.*.set.placement" => &["tiled", "floating"],
        "compositor.window_rules.apply" => &["on_open"],
        "session.window_controls" => {
            return Some(string_choices(&[
                ("Follow titlebars (auto)", "auto"),
                ("Standard (minimize, maximize, close)", "standard"),
                ("None", "none"),
            ]));
        }
        "session.backend" => &["auto", "tty", "winit"],
        _ if optional.is_some_and(Value::is_bool) => {
            return Some(vec![
                ("Inherit".into(), None),
                ("Enabled".into(), Some(Value::Boolean(true))),
                ("Disabled".into(), Some(Value::Boolean(false))),
            ]);
        }
        _ => return None,
    };
    let mut items = Vec::new();
    if optional.is_some() {
        items.push(("Inherit".into(), None));
    }
    items.extend(values.iter().map(|value| {
        (
            match *value {
                "outputs" if key == "notifications.banner_monitor" => "Matching outputs".into(),
                "short_24" => "Time (24-hour)".into(),
                "short_12" => "Time (12-hour)".into(),
                "date_time_24" => "Date and time (24-hour)".into(),
                "date_time_12" => "Date and time (12-hour)".into(),
                _ => title(value),
            },
            Some(Value::String((*value).into())),
        )
    }));
    Some(items)
}

fn list_item(key: &str) -> crate::config::Result<Value> {
    let source = match key {
        "compositor.bind" => "keys = ''\ndispatch = 'toggle-floating'\nargs = []",
        "compositor.device" => "name = ''",
        "compositor.output.display" => "name = ''",
        "compositor.gesture.bind" => "fingers = 3\ndirection = 'horizontal'\naction = 'workspace'",
        "compositor.window_rules.application" => "app_id = ''",
        "compositor.window_rules.rule" => "[match]\n[set]",
        "session.startup" => "command = ['']",
        _ => return Ok(Value::String(String::new())),
    };
    Ok(toml::from_str(source)?)
}

pub fn is_optional_list(path: &[Part]) -> bool {
    matches!(schema_key(path).as_str(), "compositor.output.display")
}

pub fn field_name(path: &[Part]) -> String {
    label(path)
}
