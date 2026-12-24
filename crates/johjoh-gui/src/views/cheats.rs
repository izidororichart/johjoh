//! The cheats window: every bundled cheat by group, with its settings.
//!
//! A modeless dialog with stock Silvestris controls. It shows and edits the
//! state in `cheat_setup`; Install writes it.

use std::collections::HashMap;

use gpui::{
    div, prelude::*, px, Context, Entity, FocusHandle, Focusable, ScrollHandle, SharedString,
    Subscription, Window,
};
use johjoh_core::cheat_catalog::{menu_name, Cheat, CheatGroup, Setting, SettingKind};
use johjoh_profiles::Port;
use silvestris::controls::{
    CheckState, Checkbox, ControlSize, PopUpButton, RadioGroup, RadioOption, Segment, Stepper,
    TabView, TextField, TextFieldEvent,
};
use silvestris::convert::hsla;
use silvestris::window_role::WindowRole;
use silvestris::ActiveTheme;

use crate::app::Johjoh;
use crate::{FocusNext, FocusPrevious};

pub const WINDOW_W: f32 = 560.;
pub const WINDOW_H: f32 = 520.;
/// HIG 09 p. 351: the space between the window's edge and its contents.
const MARGIN: f32 = 20.;

struct NumberField {
    field: Entity<TextField>,
    _events: Subscription,
}

pub struct CheatsWindow {
    root: Entity<Johjoh>,
    focus: FocusHandle,
    port: Port,
    group: CheatGroup,
    /// One scroll position for each group.
    scroll: HashMap<CheatGroup, ScrollHandle>,
    /// The text field of each number that has been shown.
    fields: HashMap<(Port, String), NumberField>,
    _root_changed: Subscription,
}

impl CheatsWindow {
    pub fn new(root: Entity<Johjoh>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let root_changed = cx.observe_in(&root, window, |_, root, window, cx| {
            // Without the checkbox or a game there is nothing to set up.
            if root.read(cx).can_set_up_cheats() {
                cx.notify();
            } else {
                window.remove_window();
            }
        });
        CheatsWindow {
            root,
            focus,
            port: Port::Kohjoh,
            group: CheatGroup::Modern,
            scroll: HashMap::new(),
            fields: HashMap::new(),
            _root_changed: root_changed,
        }
    }

    pub fn show(&mut self, port: Port, group: CheatGroup, cx: &mut Context<Self>) {
        self.port = port;
        self.group = group;
        cx.notify();
    }

    /// The field for a number, made on first use and kept in step with it.
    fn number_field(
        &mut self,
        port: Port,
        cheat: &Cheat,
        setting: &Setting,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextField> {
        let key = (port, cheat.key(setting));
        if let Some(known) = self.fields.get(&key) {
            let field = known.field.clone();
            // While someone types, the field may hold less than a valid number.
            let typing = field.read(cx).focus_handle(cx).is_focused(window);
            if !typing && field.read(cx).text() != value {
                field.update(cx, |field, cx| field.set_text(value, cx));
            }
            return field;
        }
        let label = format!("{}: {}", cheat.title(), setting.label);
        let field = cx.new(|cx| {
            let mut field = TextField::new(window, cx);
            field.set_size(ControlSize::Small, cx);
            field.set_label(label, cx);
            field.set_text(value, cx);
            field
        });
        let (cheat, setting) = (cheat.clone(), setting.clone());
        let events = cx.subscribe(&field, move |this, field, event, cx| match event {
            TextFieldEvent::Changed => {
                let text = field.read(cx).text().to_string();
                this.root.update(cx, |root, cx| {
                    root.set_cheat_value(port, &cheat, &setting, &text, cx);
                });
            }
            // Back to the last number that was allowed.
            _ => {
                let value = this.root.read(cx).cheat_setup.value(port, &cheat, &setting);
                field.update(cx, |field, cx| field.set_text(value, cx));
            }
        });
        self.fields.insert(
            key,
            NumberField {
                field: field.clone(),
                _events: events,
            },
        );
        field
    }

    fn setting_control(
        &mut self,
        port: Port,
        cheat: &Cheat,
        setting: &Setting,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (value, busy, species) = {
            let root = self.root.read(cx);
            let value = root.cheat_setup.value(port, cheat, setting);
            let catalog = root.cheat_setup.catalog();
            let species = catalog
                .filter(|_| setting.kind == SettingKind::Species)
                .and_then(|c| c.species_name(&value).map(str::to_string));
            (value, root.busy(), species)
        };
        let id = SharedString::from(cheat.key(setting));
        let root = self.root.clone();
        let choose = {
            let (cheat, setting) = (cheat.clone(), setting.clone());
            move |value: &str, cx: &mut gpui::App| {
                root.update(cx, |root, cx| {
                    root.set_cheat_value(port, &cheat, &setting, value, cx);
                });
            }
        };
        let row = div().flex().items_center().gap(px(6.));
        let caption = format!("{}:", setting.label);
        match &setting.kind {
            SettingKind::Switch => row.child(
                Checkbox::new(id, setting.label.clone())
                    .size(ControlSize::Small)
                    .checked(value.eq_ignore_ascii_case("on"))
                    .disabled(busy)
                    .on_change(move |state, _, cx| {
                        choose(
                            if *state == CheckState::On {
                                "on"
                            } else {
                                "off"
                            },
                            cx,
                        );
                    }),
            ),
            SettingKind::Choice(words) => {
                let items = words
                    .iter()
                    .map(|w| SharedString::from(menu_name(w)))
                    .collect();
                let selected = words.iter().position(|w| w.eq_ignore_ascii_case(&value));
                let words = words.clone();
                row.child(caption).child(
                    PopUpButton::new(id, setting.label.clone(), items)
                        .size(ControlSize::Small)
                        .selected(selected)
                        .disabled(busy)
                        .on_choose(move |index, _, cx| choose(&words[*index], cx)),
                )
            }
            SettingKind::Number { .. } | SettingKind::Species => {
                let field = self.number_field(port, cheat, setting, &value, window, cx);
                let enablement = if busy {
                    silvestris::core::state::Enablement::Disabled
                } else {
                    silvestris::core::state::Enablement::Enabled
                };
                field.update(cx, |field, cx| field.set_disabled(enablement, window, cx));
                let next = |up| setting.step(&value, up).filter(|next| *next != value);
                let (down, up) = (next(false), next(true));
                let stepper = Stepper::new(id, setting.label.clone())
                    .limits(!busy && down.is_some(), !busy && up.is_some())
                    .on_step(move |by, _, cx| {
                        if let Some(next) = if *by > 0 { &up } else { &down } {
                            field.update(cx, |field, cx| field.set_text(next.clone(), cx));
                            choose(next, cx);
                        }
                    });
                let field = self.fields[&(port, cheat.key(setting))].field.clone();
                row.child(caption)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .child(div().w(px(48.)).child(field))
                            .child(stepper),
                    )
                    .children(species)
            }
        }
    }

    fn cheat_row(
        &mut self,
        port: Port,
        cheat: &Cheat,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let (on, busy) = {
            let root = self.root.read(cx);
            (root.cheat_setup.is_on(port, cheat), root.busy())
        };
        let settings: Vec<_> = if on {
            cheat
                .settings
                .iter()
                .map(|setting| {
                    self.setting_control(port, cheat, setting, window, cx)
                        .into_any_element()
                })
                .collect()
        } else {
            Vec::new()
        };
        let root = self.root.clone();
        let toggled = cheat.clone();
        // What belongs to a checkbox lines up with its label.
        let under_label = theme.metrics.checkbox_size + theme.metrics.checkbox_label_gap;
        div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(
                div().flex().child(
                    Checkbox::new(SharedString::from(cheat.name.clone()), cheat.title())
                        .checked(on)
                        .disabled(busy)
                        .on_change(move |state, _, cx| {
                            let on = *state == CheckState::On;
                            root.update(cx, |root, cx| root.set_cheat_on(port, &toggled, on, cx));
                        }),
                ),
            )
            .child(
                div()
                    .pl(px(under_label))
                    .text_size(px(theme.type_.size_small))
                    .text_color(hsla(theme.colors.text_secondary))
                    .child(SharedString::from(cheat.description.clone())),
            )
            .when(!settings.is_empty(), |row| {
                row.child(
                    div()
                        .pl(px(under_label))
                        .pt(px(3.))
                        .flex()
                        .flex_wrap()
                        .gap_x(px(16.))
                        .gap_y(px(6.))
                        .text_size(px(theme.type_.size_small))
                        .children(settings),
                )
            })
    }

    /// Kohjoh and Sinjoh each have their own cheats, so with both loaded the
    /// user picks whose to set up.
    fn port_choice(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let bars = self.root.read(cx).scale_bars();
        if bars.len() < 2 {
            return None;
        }
        let ports: Vec<Port> = bars.iter().map(|bar| bar.port).collect();
        let options = bars
            .iter()
            .map(|bar| RadioOption::new(bar.caption.trim_end_matches(':')))
            .collect();
        let selected = ports.iter().position(|port| *port == self.port);
        Some(
            div()
                .debug_selector(|| "cheats-for".into())
                .flex()
                .justify_center()
                .gap(px(8.))
                .child("Cheats for:")
                .child(
                    RadioGroup::new("cheats-for", "Cheats for", options)
                        .selected(selected)
                        .on_select(cx.listener(move |this, index: &usize, _, cx| {
                            this.show(ports[*index], this.group, cx);
                        })),
                ),
        )
    }
}

impl Render for CheatsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let (bars, catalog) = {
            let root = self.root.read(cx);
            (root.scale_bars(), root.cheat_setup.catalog())
        };
        // A removed game takes its port with it.
        if !bars.iter().any(|bar| bar.port == self.port) {
            if let Some(bar) = bars.first() {
                self.port = bar.port;
            }
        }
        let port = self.port;
        let cheats: Vec<Cheat> = catalog
            .iter()
            .flat_map(|c| c.group(self.group))
            .cloned()
            .collect();
        let rows: Vec<_> = cheats
            .iter()
            .map(|cheat| self.cheat_row(port, cheat, window, cx).into_any_element())
            .collect();
        let tabs = CheatGroup::ALL
            .iter()
            .map(|group| Segment::new(group.name(), group.name()))
            .collect();
        let scroll = self.scroll.entry(self.group).or_default().clone();

        div()
            .size_full()
            .key_context(crate::CONTEXT)
            .track_focus(&self.focus)
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrevious, window, cx| window.focus_prev(cx))
            .font_family(theme.type_.ui)
            .text_size(px(theme.type_.size_regular))
            .text_color(hsla(theme.colors.text))
            .child(
                silvestris::chrome::WindowFrame::new("Cheats")
                    .role(WindowRole::Dialog)
                    .child(
                        div()
                            .size_full()
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .px(px(MARGIN))
                            .pt(px(14.))
                            .pb(px(MARGIN))
                            .children(self.port_choice(cx))
                            .child(
                                div().flex_1().min_h_0().flex().flex_col().child(
                                    TabView::new("cheat-groups")
                                        .tabs(tabs, self.group.name())
                                        .scroll_handle(scroll)
                                        .on_select(cx.listener(
                                            |this, id: &SharedString, _, cx| {
                                                let group = CheatGroup::ALL
                                                    .into_iter()
                                                    .find(|group| group.name() == &**id);
                                                if let Some(group) = group {
                                                    this.show(this.port, group, cx);
                                                }
                                            },
                                        ))
                                        .child(
                                            div().flex().flex_col().gap(px(12.)).children(rows),
                                        ),
                                ),
                            )
                            .child(
                                div()
                                    .text_center()
                                    .text_size(px(theme.type_.size_small))
                                    .text_color(hsla(theme.colors.text_secondary))
                                    .child("Install puts these on the SD card. You can change them in the game too."),
                            ),
                    ),
            )
    }
}
