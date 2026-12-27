use std::collections::HashMap;

use knave_ui::{HeadingLevel, toolkit::*};
use toml::Value;

use crate::{
    REFRESH_DISPLAYS, footer_button,
    forms::{Edit, Op, Part, Path, get, id, path},
    text,
};

use wayland_client::{
    Connection, Dispatch, QueueHandle,
    protocol::{wl_output, wl_registry},
};
use wayland_protocols::xdg::xdg_output::zv1::client::{zxdg_output_manager_v1, zxdg_output_v1};

#[derive(Default, Debug)]
pub struct Display {
    pub name: String,
    pub description: String,
    pub position: Option<[i32; 2]>,
    pub size: Option<[i32; 2]>,
    pub current: Option<Mode>,
    pub modes: Vec<Mode>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Mode {
    pub width: i32,
    pub height: i32,
    pub refresh: i32,
}

impl Display {
    pub fn label(&self) -> &str {
        if self.name.starts_with("eDP") || self.name.starts_with("LVDS") {
            "Built-in display"
        } else if self.name.is_empty() {
            "Unknown display"
        } else {
            &self.name
        }
    }
}
impl Mode {
    pub fn selector(self) -> String {
        format!(
            "{}x{}@{}",
            self.width,
            self.height,
            f64::from(self.refresh) / 1000.0
        )
    }

    pub fn label(self) -> String {
        format!(
            "{} × {} · {} Hz",
            self.width,
            self.height,
            f64::from(self.refresh) / 1000.0
        )
    }
}

#[derive(Default)]
struct Probe {
    outputs: Vec<(u32, wl_output::WlOutput, Display)>,
    removed: Vec<u32>,
    manager: Option<zxdg_output_manager_v1::ZxdgOutputManagerV1>,
}

pub fn connected() -> Option<Vec<Display>> {
    let connection = Connection::connect_to_env().ok()?;
    let mut queue = connection.new_event_queue();
    let handle = queue.handle();
    let _registry = connection.display().get_registry(&handle, ());
    let mut probe = Probe::default();
    queue.roundtrip(&mut probe).ok()?;
    let _logical_outputs = probe.manager.as_ref().map(|manager| {
        probe
            .outputs
            .iter()
            .enumerate()
            .map(|(index, (_, output, _))| manager.get_xdg_output(output, &handle, index))
            .collect::<Vec<_>>()
    });
    queue.roundtrip(&mut probe).ok()?;
    let mut displays = probe
        .outputs
        .into_iter()
        .filter(|(name, _, _)| !probe.removed.contains(name))
        .map(|(_, _, mut display)| {
            display.modes.sort_unstable_by(|a, b| b.cmp(a));
            display.modes.dedup();
            display
        })
        .collect::<Vec<_>>();
    displays.sort_by(|a, b| {
        a.position
            .cmp(&b.position)
            .then_with(|| a.name.cmp(&b.name))
    });
    Some(displays)
}

impl Dispatch<wl_registry::WlRegistry, ()> for Probe {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => match interface.as_str() {
                "wl_output" => {
                    let index = state.outputs.len();
                    state.outputs.push((
                        name,
                        registry.bind(name, version.min(4), handle, index),
                        Display::default(),
                    ));
                }
                "zxdg_output_manager_v1" => {
                    state.manager = Some(registry.bind(name, version.min(3), handle, ()));
                }
                _ => {}
            },
            wl_registry::Event::GlobalRemove { name } => state.removed.push(name),
            _ => {}
        }
    }
}

impl Dispatch<wl_output::WlOutput, usize> for Probe {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let display = &mut state.outputs[*index].2;
        match event {
            wl_output::Event::Name { name } => display.name = name,
            wl_output::Event::Description { description } => display.description = description,
            wl_output::Event::Mode {
                flags,
                width,
                height,
                refresh,
            } => {
                let mode = Mode {
                    width,
                    height,
                    refresh,
                };
                if width > 0 && height > 0 && (1000..=1_000_000).contains(&refresh) {
                    display.modes.push(mode);
                }
                if matches!(flags, wayland_client::WEnum::Value(flags) if flags.contains(wl_output::Mode::Current))
                {
                    display.current = Some(mode);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<zxdg_output_v1::ZxdgOutputV1, usize> for Probe {
    fn event(
        state: &mut Self,
        _: &zxdg_output_v1::ZxdgOutputV1,
        event: zxdg_output_v1::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let display = &mut state.outputs[*index].2;
        match event {
            zxdg_output_v1::Event::Name { name } if display.name.is_empty() => display.name = name,
            zxdg_output_v1::Event::Description { description }
                if display.description.is_empty() =>
            {
                display.description = description;
            }
            zxdg_output_v1::Event::LogicalPosition { x, y } => display.position = Some([x, y]),
            zxdg_output_v1::Event::LogicalSize { width, height } if width > 0 && height > 0 => {
                display.size = Some([width, height]);
            }
            _ => {}
        }
    }
}

wayland_client::delegate_noop!(Probe: ignore zxdg_output_manager_v1::ZxdgOutputManagerV1);

pub fn inventory(
    displays: Option<&[Display]>,
    draft: &Value,
    edits: &HashMap<Path, Edit>,
    actions: &mut HashMap<ElementId, Op>,
    mirrored: bool,
) -> Element {
    let mut content = vec![
        Element::new(64, Widget::Panel)
            .class("plain")
            .layout(Layout::new().flow(Flow::Row).align(Align::Center))
            .children(vec![
                Element::heading(60, "Connected displays", HeadingLevel::H2),
                crate::small_button(REFRESH_DISPLAYS, "Refresh", ButtonVariant::Ghost),
            ]),
    ];
    match displays {
        None => {
            content.push(text(
                61,
                "Display detection requires Wayland. You can still add display rules.",
            ));
        }
        Some([]) => content.push(text(61, "No displays were reported by the session.")),
        Some(displays) => {
            let map = monitor_map(displays, mirrored);
            let has_map = map.is_some() && displays.len() > 1;
            content.extend(map);
            let rules = path("compositor.output.display");
            let entries = get(draft, &rules).and_then(Value::as_array);
            for (index, display) in displays.iter().enumerate() {
                let item = [Part::Key("connected-displays".into()), Part::Index(index)];
                let connector = if display.name.is_empty() {
                    "Unknown connector"
                } else {
                    &display.name
                };
                let heading = if has_map {
                    format!("{}  {connector}", index + 1)
                } else {
                    display.label().to_owned()
                };
                let mut details = vec![Element::heading(
                    id(&item, "heading"),
                    heading,
                    HeadingLevel::H3,
                )];
                if displays.len() > 1
                    && !display.description.is_empty()
                    && display.description != display.name
                {
                    details.push(text(id(&item, "description"), &display.description));
                }
                let mut summary = Vec::new();
                if let Some(mode) = display.current {
                    if displays.len() == 1 {
                        summary.push(format!("{connector} · {} Hz", mode.refresh as f64 / 1000.));
                    } else {
                        summary.push(mode.label());
                    }
                }
                if let Some([x, y]) = display.position.filter(|_| !mirrored && displays.len() > 1) {
                    summary.push(format!("Position {x}, {y}"));
                }
                if !summary.is_empty() {
                    details.push(text(id(&item, "summary"), summary.join("  ·  ")).class("muted"));
                }
                let mut details = vec![
                    Element::new(id(&item, "info"), Widget::Panel)
                        .class("plain")
                        .layout(Layout::new().gap(2.))
                        .children(details),
                ];
                if !mirrored && !display.name.is_empty() {
                    let existing = entries.and_then(|entries| {
                        entries.iter().enumerate().rposition(|(index, value)| {
                            let mut name_path = rules.clone();
                            name_path.extend([Part::Index(index), Part::Key("name".into())]);
                            edits
                                .get(&name_path)
                                .map(|edit| edit.text.trim())
                                .or_else(|| value.get("name").and_then(Value::as_str))
                                .is_some_and(|name| name.eq_ignore_ascii_case(&display.name))
                        })
                    });
                    let button = id(&item, "configure");
                    actions.insert(
                        ElementId(button),
                        Op::ConfigureDisplay(display.name.clone(), existing),
                    );
                    details.push(footer_button(
                        button,
                        if existing.is_some() {
                            "Edit rule"
                        } else {
                            "Add rule"
                        },
                        ButtonVariant::Secondary,
                    ));
                }
                content.push(
                    Element::new(id(&item, "card"), Widget::Panel)
                        .class("plain")
                        .layout(Layout::new().flow(Flow::Row).align(Align::Center))
                        .children(details),
                );
            }
        }
    }
    Element::new(62, Widget::Panel)
        .class("settings-group")
        .children(content)
}

fn arrangement(displays: &[Display]) -> Option<Element> {
    let rectangles = displays
        .iter()
        .map(|display| {
            let [x, y] = display.position?.map(|value| value as f32);
            let [width, height] = display.size?.map(|value| value as f32);
            Some([x, y, width, height])
        })
        .collect::<Option<Vec<_>>>()?;
    let left = rectangles.iter().map(|r| r[0]).reduce(f32::min)?;
    let top = rectangles.iter().map(|r| r[1]).reduce(f32::min)?;
    let width = rectangles.iter().map(|r| r[0] + r[2]).reduce(f32::max)? - left;
    let height = rectangles.iter().map(|r| r[1] + r[3]).reduce(f32::max)? - top;
    let scale = (350.0 / width).min(146.0 / height);
    let mut children = Vec::new();
    for (index, [x, y, width, height]) in rectangles.into_iter().enumerate() {
        let item = [Part::Key("monitor-map".into()), Part::Index(index)];
        let width = width * scale;
        let height = height * scale;
        children.push(
            Element::new(id(&item, "outline"), Widget::Panel)
                .class("monitor-tile")
                .layout(
                    Layout::new()
                        .width(Length::Px((width - 2.0).max(1.0)))
                        .height(Length::Px((height - 2.0).max(1.0)))
                        .offset([(x - left) * scale + 12.0, (y - top) * scale + 12.0])
                        .justify(Justify::Center),
                )
                .children(if width >= 22.0 && height >= 24.0 {
                    vec![text(id(&item, "number"), (index + 1).to_string())]
                } else {
                    Vec::new()
                }),
        );
    }
    Some(
        Element::new(63, Widget::Panel)
            .class("monitor-map")
            .layout(
                Layout::new()
                    .flow(Flow::Overlay)
                    .height(Length::Px(height * scale + 24.0)),
            )
            .children(children),
    )
}

fn monitor_map(displays: &[Display], mirrored: bool) -> Option<Element> {
    if let [display] = displays {
        let mode = display
            .current
            .map(|m| format!(" · {} × {}", m.width, m.height))
            .unwrap_or_default();
        return Some(
            Element::new(63, Widget::Panel)
                .class("monitor-map")
                .layout(Layout::new().padding(16.).align(Align::Center))
                .children(vec![
                    Element::new(65, Widget::Panel)
                        .class("monitor-tile")
                        .layout(
                            Layout::new()
                                .width(Length::Px(260.))
                                .height(Length::Px(115.))
                                .justify(Justify::Center),
                        )
                        .children(vec![
                            text(66, display.label()),
                            text(67, format!("{}{mode}", display.name)).class("muted"),
                        ]),
                ]),
        );
    }
    arrangement(displays).filter(|_| !mirrored)
}
