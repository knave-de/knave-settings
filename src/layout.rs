use knave_config::{LayoutConfig, MasterPosition, NewWindowPlacement};
use knave_ui::{HeadingLevel, toolkit::*};
use toml::Value;

use crate::{config, text};

pub const CSS: &str = "
.layout-caption { font-weight: 700; }
.layout-percent { color: var(--text-accent); text-align: right; }
.layout-muted { color: var(--text-secondary); font-size: 13px; }
.layout-legend { color: var(--text-secondary); font-size: 12px; }
.layout-diagram { background-color: var(--surface-sunken); border-radius: 8px; }
.layout-tile { background-color: var(--surface); border: 1px solid var(--border-strong); border-radius: 4px; }
.layout-master { background-color: var(--surface-selected); border-color: var(--accent); }
.layout-focused { border-color: var(--text-secondary); }
.layout-new { background-color: var(--accent); border-color: var(--accent); }
";

const POSITION: u64 = 400;
const SIZE: u64 = 404;
const PLACEMENT: u64 = 405;
const INHERIT: u64 = 406;

pub const POSITIONS: [(MasterPosition, &str); 4] = [
    (MasterPosition::Left, "Left"),
    (MasterPosition::Right, "Right"),
    (MasterPosition::Top, "Top"),
    (MasterPosition::Bottom, "Bottom"),
];

const PLACEMENTS: [(NewWindowPlacement, &str); 5] = [
    (NewWindowPlacement::StackEnd, "End of stack"),
    (NewWindowPlacement::StackStart, "Start of stack"),
    (NewWindowPlacement::Master, "As master"),
    (NewWindowPlacement::BeforeFocused, "Before focused window"),
    (NewWindowPlacement::AfterFocused, "After focused window"),
];

pub fn action(
    action: &Action,
    draft: &mut Value,
    defaults: &config::LayoutDefaults,
    size_preview: &mut Option<u8>,
) -> config::Result<bool> {
    let layout = draft["compositor"]["layout"]
        .as_table_mut()
        .expect("serialized layout table");
    let (key, value) = match *action {
        Action::Activated(ElementId(id)) if (POSITION..SIZE).contains(&id) => (
            "master_position",
            POSITIONS[(id - POSITION) as usize].0.as_str().into(),
        ),
        Action::ValueChanged(ElementId(SIZE), size) => {
            *size_preview = Some(master_percent(size));
            return Ok(true);
        }
        Action::ValueCommitted(ElementId(SIZE), size) => {
            *size_preview = None;
            let size = i64::from(master_percent(size));
            let current = layout
                .get("master_percent")
                .and_then(Value::as_integer)
                .unwrap_or(i64::from(defaults.values.master_percent));
            if size == current {
                return Ok(true);
            }
            ("master_percent", size.into())
        }
        Action::Cancelled(ElementId(SIZE)) => {
            *size_preview = None;
            return Ok(true);
        }
        Action::Selected(ElementId(PLACEMENT), index) => {
            let Some((placement, _)) = PLACEMENTS.get(index as usize) else {
                return Ok(false);
            };
            ("new_window", placement.as_str().into())
        }
        Action::Activated(ElementId(INHERIT)) => {
            if let Some(error) = &defaults.reset_error {
                return Err(format!("Could not inherit the layout. {error}").into());
            }
            layout.retain(|key, _| !config::LAYOUT_KEYS.contains(&key));
            return Ok(true);
        }
        _ => return Ok(false),
    };
    layout.insert(key.into(), value);
    Ok(true)
}

fn master_percent(value: f64) -> u8 {
    value.round().clamp(10.0, 90.0) as u8
}

fn effective(overrides: &Value, defaults: LayoutConfig) -> config::Result<LayoutConfig> {
    let mut layout = toml::Table::try_from(defaults)?;
    for key in config::LAYOUT_KEYS {
        if let Some(value) = overrides.get(key) {
            layout.insert(key.into(), value.clone());
        }
    }
    Ok(Value::Table(layout).try_into()?)
}

pub fn editor(
    draft: &Value,
    defaults: LayoutConfig,
    compact: bool,
    size_preview: Option<u8>,
) -> config::Result<Element> {
    let overrides = &draft["compositor"]["layout"];
    let mut layout = effective(overrides, defaults)?;
    if let Some(size) = size_preview {
        layout.master_percent = size;
    }
    let count = config::LAYOUT_KEYS
        .iter()
        .filter(|key| overrides.get(**key).is_some())
        .count();
    let source = match count {
        0 => "Inheriting layout defaults".into(),
        1 => "1 user override".into(),
        _ => format!("{count} user overrides"),
    };
    let mut inherit =
        Element::action_button(INHERIT, "Use inherited layout", ButtonVariant::Secondary)
            .layout(Layout::new().width(Length::Auto).min_width(174.0));
    inherit.enabled = count != 0;

    let position = panel(
        411,
        Layout::new().gap(7.0),
        vec![
            caption(412, "Master position"),
            panel(
                413,
                Layout::new().flow(Flow::Grid { columns: 4 }).gap(6.0),
                POSITIONS
                    .iter()
                    .enumerate()
                    .map(|(index, (position, label))| {
                        Element::new(
                            POSITION + index as u64,
                            Widget::Selectable {
                                label: (*label).into(),
                                selected: *position == layout.master_position,
                            },
                        )
                    })
                    .collect(),
            ),
        ],
    );
    let size = panel(
        416,
        Layout::new().gap(3.0),
        vec![
            panel(
                417,
                Layout::new().flow(Flow::Row),
                vec![
                    caption(418, "Master size"),
                    text(419, format!("{}%", layout.master_percent))
                        .class("layout-percent")
                        .layout(Layout::new().width(Length::Px(52.0))),
                ],
            ),
            Element::new(
                SIZE,
                Widget::Slider(Slider::new(
                    10.0,
                    90.0,
                    f64::from(layout.master_percent),
                    Some(1.0),
                )?),
            )
            .semantics(
                Semantics::new()
                    .name("Master size")
                    .description("Percentage of the workspace"),
            )
            .layout(Layout::new().height(Length::Px(28.0))),
        ],
    );
    let placement = panel(
        421,
        Layout::new().gap(7.0),
        vec![
            caption(422, "New window placement"),
            Element::new(
                PLACEMENT,
                Widget::Dropdown {
                    label: "New window placement".into(),
                    items: PLACEMENTS
                        .iter()
                        .enumerate()
                        .map(|(index, (_, label))| MenuItem::option(index as u64, *label))
                        .collect(),
                    selected: PLACEMENTS
                        .iter()
                        .position(|(placement, _)| *placement == layout.new_window)
                        .map(|index| index as u64),
                },
            )
            .semantics(Semantics::new().name("New window placement")),
        ],
    );
    let preview = panel(
        423,
        Layout::new().gap(7.0),
        vec![
            caption(424, "Layout preview"),
            diagram(layout),
            panel(
                425,
                Layout::new().flow(Flow::Row).gap(14.0),
                vec![
                    legend(450, "Master", "layout-master"),
                    legend(453, "Stack", "layout-tile"),
                    legend(456, "Focused", "layout-focused"),
                    legend(459, "New window", "layout-new"),
                ],
            ),
        ],
    );
    let columns = if compact {
        Flow::Column
    } else {
        Flow::Grid { columns: 2 }
    };
    Ok(Element::new(410, Widget::Panel)
        .class("settings-group")
        .children(vec![
            Element::heading(426, "Master and stack", HeadingLevel::H2),
            panel(
                427,
                Layout::new().flow(columns).gap(16.0),
                vec![
                    preview,
                    panel(
                        428,
                        Layout::new().gap(12.0),
                        vec![position, size, placement],
                    ),
                ],
            ),
            panel(
                429,
                Layout::new().flow(Flow::Row).align(Align::Center),
                vec![text(430, source).class("layout-muted"), inherit],
            ),
        ]))
}

fn caption(id: u64, label: &str) -> Element {
    text(id, label).class("layout-caption")
}

fn panel(id: u64, layout: Layout, children: Vec<Element>) -> Element {
    Element::new(id, Widget::Panel)
        .without_surface()
        .layout(layout)
        .children(children)
}

fn tile(id: u64, class: &str, layout: Layout) -> Element {
    Element::new(id, Widget::Panel)
        .class("layout-tile")
        .class(class)
        .layout(layout)
}

fn legend(id: u64, label: &str, class: &str) -> Element {
    panel(
        id,
        Layout::new()
            .width(Length::Auto)
            .flow(Flow::Row)
            .align(Align::Center)
            .gap(6.0),
        vec![
            tile(
                id + 1,
                class,
                Layout::new()
                    .width(Length::Px(12.0))
                    .height(Length::Px(12.0)),
            ),
            text(id + 2, label)
                .class("layout-legend")
                .layout(Layout::new().width(Length::Auto)),
        ],
    )
}

fn diagram(layout: LayoutConfig) -> Element {
    let position = layout.master_position;
    let side_by_side = position.is_horizontal_split();
    let reversed = matches!(position, MasterPosition::Right | MasterPosition::Bottom);
    let fraction = Length::Percent(f32::from(layout.master_percent) / 100.0);
    let (split_flow, stack_flow, master_size) = if side_by_side {
        (
            Flow::Row,
            Flow::Column,
            Layout::new().width(fraction).height(Length::Fill),
        )
    } else {
        (Flow::Column, Flow::Row, Layout::new().height(fraction))
    };

    // The example starts with a master and three stack windows, with the
    // middle stack window focused so all five insertion points are distinct.
    let new_index = match layout.new_window {
        NewWindowPlacement::Master => 0,
        NewWindowPlacement::StackStart => 1,
        NewWindowPlacement::BeforeFocused => 2,
        NewWindowPlacement::AfterFocused => 3,
        NewWindowPlacement::StackEnd => 4,
    };
    let focused_index = if new_index <= 2 { 3 } else { 2 };
    let master = tile(
        432,
        if new_index == 0 {
            "layout-new"
        } else {
            "layout-master"
        },
        master_size,
    );
    let stack = panel(
        433,
        Layout::new().flow(stack_flow).height(Length::Fill).gap(6.0),
        (1..=4)
            .map(|index| {
                let class = if index == new_index {
                    "layout-new"
                } else if index == focused_index {
                    "layout-focused"
                } else {
                    "layout-stack"
                };
                tile(433 + index, class, Layout::new().height(Length::Fill))
            })
            .collect(),
    );
    let tiles = if reversed {
        vec![stack, master]
    } else {
        vec![master, stack]
    };
    let placement = PLACEMENTS
        .iter()
        .find(|(placement, _)| *placement == layout.new_window)
        .map(|(_, label)| *label)
        .unwrap_or_default();
    Element::new(431, Widget::Panel)
        .class("layout-diagram")
        .layout(
            Layout::new()
                .flow(split_flow)
                .height(Length::Px(192.0))
                .padding(10.0)
                .gap(6.0),
        )
        .semantics(Semantics::new().name("Layout preview").description(format!(
            "Master on the {}, {}%. New window placement is {}.",
            position.as_str(),
            layout.master_percent,
            placement.to_lowercase()
        )))
        .children(tiles)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PAGES, Settings, TILING_TAB};
    use knave_app::{AppContext, AppResult, Application};

    #[test]
    fn layout_editor_saves_and_removes_only_known_overrides() -> AppResult {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("config.toml");
        std::fs::write(
            &file,
            "[compositor.layout]\nmaster_percent = 50\nfuture = true # keep\n",
        )?;
        let mut app = Settings::new(file.clone())?;
        app.page = PAGES
            .iter()
            .position(|page| page.title == "Windows")
            .unwrap();
        app.window_tab = TILING_TAB;
        app.render()?;
        let mut ctx = AppContext::headless([1040.0, 760.0], 1.0);
        app.action(Action::Activated(ElementId(POSITION + 3)), &mut ctx)?;
        app.action(Action::ValueChanged(ElementId(SIZE), 72.0), &mut ctx)?;
        assert_eq!(
            app.draft["compositor"]["layout"]["master_percent"].as_integer(),
            Some(50)
        );
        app.action(Action::Cancelled(ElementId(SIZE)), &mut ctx)?;
        assert_eq!(app.layout_size_preview, None);
        app.action(Action::ValueCommitted(ElementId(SIZE), 72.0), &mut ctx)?;
        app.action(Action::Selected(ElementId(PLACEMENT), 4), &mut ctx)?;
        let saved = config::save(&file, &app.baseline, &app.draft, |_| Ok(()))?;
        let overrides = &saved.values["compositor"]["layout"];
        assert_eq!(
            effective(overrides, saved.layout_defaults.values)?,
            LayoutConfig {
                master_percent: 72,
                master_position: MasterPosition::Bottom,
                new_window: NewWindowPlacement::AfterFocused,
            }
        );
        app.load();

        // An explicit override matching the inherited value is still removable.
        app.action(Action::ValueCommitted(ElementId(SIZE), 50.0), &mut ctx)?;
        config::save(&file, &app.baseline, &app.draft, |_| Ok(()))?;
        app.load();
        app.action(Action::Activated(ElementId(INHERIT)), &mut ctx)?;
        let reset = config::save(&file, &app.baseline, &app.draft, |_| Ok(()))?;
        let overrides = reset.values["compositor"]["layout"].as_table().unwrap();
        assert_eq!(overrides.keys().collect::<Vec<_>>(), vec!["future"]);
        assert_eq!(reset.layout_defaults.values, LayoutConfig::default());
        assert!(std::fs::read_to_string(file)?.contains("future = true # keep"));
        Ok(())
    }
}
