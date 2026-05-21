//! Configure-launch wizard for the agent-group launcher.
//!
//! Compact neutral-dark modal. Numbers-only layout grid, simple toggle row.

use crate::appearance::Appearance;
use crate::workspace::agent_group::AgentProvider;
use pathfinder_color::ColorU;
use pathfinder_geometry::vector::vec2f;
use warp_core::ui::theme::Fill;
use warpui::elements::{
    Align, Border, ConstrainedBox, Container, CornerRadius, CrossAxisAlignment, DropShadow, Empty,
    Flex, Hoverable, MainAxisAlignment, MainAxisSize, MouseStateHandle, Padding, ParentElement,
    Radius, Text,
};
use warpui::keymap::FixedBinding;
use warpui::platform::Cursor;
use warpui::{
    AppContext, Element, Entity, SingletonEntity, TypedActionView, View, ViewContext,
};

pub const LAYOUT_COUNTS: [u32; 9] = [1, 2, 4, 6, 8, 10, 12, 14, 16];

/// --- Palette ---
const C_BACKDROP: ColorU = ColorU { r: 0, g: 0, b: 0, a: 200 };
const C_MODAL_BG: ColorU = ColorU { r: 17, g: 21, b: 28, a: 255 };
const C_MODAL_BORDER: ColorU = ColorU { r: 60, g: 67, b: 78, a: 130 };
const C_CARD_BG: ColorU = ColorU { r: 22, g: 27, b: 34, a: 255 };
const C_CARD_BORDER: ColorU = ColorU { r: 55, g: 62, b: 72, a: 160 };
const C_CARD_HOVER: ColorU = ColorU { r: 30, g: 36, b: 44, a: 255 };
const C_SELECTED_BG: ColorU = ColorU { r: 30, g: 36, b: 44, a: 255 };
const C_SELECTED_BORDER: ColorU = ColorU { r: 88, g: 166, b: 255, a: 255 };
const C_LAUNCH_BG: ColorU = ColorU { r: 35, g: 134, b: 54, a: 255 };
const C_LAUNCH_BG_HOVER: ColorU = ColorU { r: 46, g: 160, b: 67, a: 255 };
const C_LAUNCH_BORDER: ColorU = ColorU { r: 56, g: 178, b: 80, a: 255 };
const C_TEXT_PRIMARY: ColorU = ColorU { r: 240, g: 246, b: 252, a: 255 };
const C_TEXT_SECONDARY: ColorU = ColorU { r: 201, g: 209, b: 217, a: 255 };
const C_TEXT_MUTED: ColorU = ColorU { r: 139, g: 148, b: 158, a: 255 };
const C_TOGGLE_KNOB: ColorU = ColorU { r: 255, g: 255, b: 255, a: 255 };

pub(crate) fn init(app: &mut AppContext) {
    use warpui::keymap::macros::*;
    app.register_fixed_bindings(vec![
        FixedBinding::new("escape", AgentGroupWizardAction::Close, id!("AgentGroupWizard")),
        FixedBinding::new("enter", AgentGroupWizardAction::Launch, id!("AgentGroupWizard")),
    ]);
}

#[derive(Debug)]
pub enum AgentGroupWizardAction {
    SelectCount(u32),
    SelectProvider(AgentProvider),
    ToggleBypassPermissions,
    Launch,
    Close,
}

pub enum AgentGroupWizardEvent {
    Close,
    Launch {
        count: u32,
        provider: AgentProvider,
        bypass_permissions: bool,
    },
}

pub struct AgentGroupWizard {
    selected_count: u32,
    selected_provider: AgentProvider,
    bypass_permissions: bool,
    layout_buttons: [MouseStateHandle; 9],
    provider_buttons: [MouseStateHandle; 3],
    bypass_toggle_state: MouseStateHandle,
    launch_button: MouseStateHandle,
    cancel_button: MouseStateHandle,
}

impl AgentGroupWizard {
    pub fn new(_ctx: &mut ViewContext<Self>) -> Self {
        AgentGroupWizard {
            selected_count: 4,
            selected_provider: AgentProvider::Claude,
            bypass_permissions: true,
            layout_buttons: Default::default(),
            provider_buttons: Default::default(),
            bypass_toggle_state: Default::default(),
            launch_button: Default::default(),
            cancel_button: Default::default(),
        }
    }

    pub fn reset(&mut self) {
        self.selected_count = 4;
        self.selected_provider = AgentProvider::Claude;
        self.bypass_permissions = true;
    }
}

impl Entity for AgentGroupWizard {
    type Event = AgentGroupWizardEvent;
}

/// Compact layout cell — 110×52, just the number inside.
fn layout_cell(
    count: u32,
    selected: bool,
    mouse_state: MouseStateHandle,
    family: warpui::fonts::FamilyId,
) -> Box<dyn Element> {
    Hoverable::new(mouse_state, move |state| {
        let hovered = state.is_mouse_over_element();
        let bg = if selected || hovered { C_SELECTED_BG } else { C_CARD_BG };
        let border = if selected { C_SELECTED_BORDER } else { C_CARD_BORDER };
        let text_color = if selected { C_TEXT_PRIMARY } else { C_TEXT_SECONDARY };

        let text = Text::new_inline(count.to_string(), family, 16.0)
            .with_color(text_color)
            .finish();

        let inner = ConstrainedBox::new(Align::new(text).finish())
            .with_width(110.0)
            .with_height(52.0)
            .finish();

        Container::new(inner)
            .with_background(Fill::Solid(bg))
            .with_border(Border::all(1.0).with_border_fill(Fill::Solid(border)))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(10.0)))
            .finish()
    })
    .with_cursor(Cursor::PointingHand)
    .on_click(move |ctx, _, _| {
        ctx.dispatch_typed_action(AgentGroupWizardAction::SelectCount(count));
    })
    .finish()
}

fn provider_pill(
    provider: AgentProvider,
    selected: bool,
    mouse_state: MouseStateHandle,
    family: warpui::fonts::FamilyId,
) -> Box<dyn Element> {
    Hoverable::new(mouse_state, move |state| {
        let hovered = state.is_mouse_over_element();
        let bg = if selected || hovered { C_SELECTED_BG } else { C_CARD_BG };
        let border = if selected { C_SELECTED_BORDER } else { C_CARD_BORDER };
        let text_color = if selected { C_TEXT_PRIMARY } else { C_TEXT_SECONDARY };

        let text = Text::new_inline(provider.label().to_string(), family, 12.0)
            .with_color(text_color)
            .finish();

        let inner = ConstrainedBox::new(Align::new(text).finish())
            .with_width(140.0)
            .with_height(38.0)
            .finish();

        Container::new(inner)
            .with_background(Fill::Solid(bg))
            .with_border(Border::all(1.0).with_border_fill(Fill::Solid(border)))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(19.0)))
            .finish()
    })
    .with_cursor(Cursor::PointingHand)
    .on_click(move |ctx, _, _| {
        ctx.dispatch_typed_action(AgentGroupWizardAction::SelectProvider(provider));
    })
    .finish()
}

/// Compact inline toggle: small label on the left, switch on the right.
fn bypass_toggle_row(
    bypass_on: bool,
    mouse_state: MouseStateHandle,
    family: warpui::fonts::FamilyId,
) -> Box<dyn Element> {
    Hoverable::new(mouse_state, move |_state| {
        let label = Text::new_inline(
            "Skip permission prompts".to_string(),
            family,
            12.0,
        )
        .with_color(C_TEXT_SECONDARY)
        .finish();

        // 36×20 switch.
        let knob = ConstrainedBox::new(Empty::new().finish())
            .with_width(14.0)
            .with_height(14.0)
            .finish();
        let knob_styled = Container::new(knob)
            .with_background(Fill::Solid(C_TOGGLE_KNOB))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(7.0)))
            .finish();
        let knob_aligned = ConstrainedBox::new(if bypass_on {
            Align::new(knob_styled).right().finish()
        } else {
            Align::new(knob_styled).left().finish()
        })
        .with_width(32.0)
        .with_height(16.0)
        .finish();
        let switch_bg = if bypass_on { C_LAUNCH_BG } else { C_CARD_BORDER };
        let switch = Container::new(knob_aligned)
            .with_horizontal_padding(2.0)
            .with_background(Fill::Solid(switch_bg))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(10.0)))
            .finish();

        Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(label)
            .with_child(Container::new(switch).with_padding_left(10.0).finish())
            .finish()
    })
    .with_cursor(Cursor::PointingHand)
    .on_click(|ctx, _, _| {
        ctx.dispatch_typed_action(AgentGroupWizardAction::ToggleBypassPermissions);
    })
    .finish()
}

#[derive(Copy, Clone)]
enum FooterAction {
    Launch,
    Close,
}

fn footer_btn(
    label: String,
    primary: bool,
    which: FooterAction,
    mouse_state: MouseStateHandle,
    family: warpui::fonts::FamilyId,
) -> Box<dyn Element> {
    let label_for_closure = label.clone();
    Hoverable::new(mouse_state, move |state| {
        let hovered = state.is_mouse_over_element();
        let (bg, border, text_color, width) = if primary {
            let bg = if hovered { C_LAUNCH_BG_HOVER } else { C_LAUNCH_BG };
            (bg, C_LAUNCH_BORDER, C_TEXT_PRIMARY, 240.0_f32)
        } else {
            let bg = if hovered { C_CARD_HOVER } else { C_CARD_BG };
            (bg, C_CARD_BORDER, C_TEXT_SECONDARY, 100.0_f32)
        };

        let text = Text::new_inline(label_for_closure.clone(), family, 12.0)
            .with_color(text_color)
            .finish();

        let inner = ConstrainedBox::new(Align::new(text).finish())
            .with_width(width)
            .with_height(40.0)
            .finish();

        Container::new(inner)
            .with_background(Fill::Solid(bg))
            .with_border(Border::all(1.0).with_border_fill(Fill::Solid(border)))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(10.0)))
            .finish()
    })
    .with_cursor(Cursor::PointingHand)
    .on_click(move |ctx, _, _| {
        let action = match which {
            FooterAction::Launch => AgentGroupWizardAction::Launch,
            FooterAction::Close => AgentGroupWizardAction::Close,
        };
        ctx.dispatch_typed_action(action);
    })
    .finish()
}

impl View for AgentGroupWizard {
    fn ui_name() -> &'static str {
        "AgentGroupWizard"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let ui_family = appearance.ui_font_family();
        let header_family = appearance.header_font_family();

        // --- Title ---
        let title = Text::new_inline("Launch agents".to_string(), header_family, 18.0)
            .with_color(C_TEXT_PRIMARY)
            .finish();

        // --- Layout grid 3×3 (numbers only) ---
        let mut grid_rows: Vec<Box<dyn Element>> = Vec::with_capacity(3);
        for row_idx in 0..3usize {
            let mut row = Flex::row()
                .with_main_axis_alignment(MainAxisAlignment::Center)
                .with_main_axis_size(MainAxisSize::Min);
            for col_idx in 0..3usize {
                let idx = row_idx * 3 + col_idx;
                let count = LAYOUT_COUNTS[idx];
                let cell = layout_cell(
                    count,
                    self.selected_count == count,
                    self.layout_buttons[idx].clone(),
                    ui_family,
                );
                row = row.with_child(
                    Container::new(cell).with_padding(Padding::uniform(4.0)).finish(),
                );
            }
            grid_rows.push(row.finish());
        }
        let grid = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_main_axis_size(MainAxisSize::Min)
            .with_children(grid_rows)
            .finish();

        // --- Provider pills ---
        let providers = [
            AgentProvider::Claude,
            AgentProvider::Gemini,
            AgentProvider::Codex,
        ];
        let mut provider_row = Flex::row()
            .with_main_axis_alignment(MainAxisAlignment::Center)
            .with_main_axis_size(MainAxisSize::Min);
        for (i, p) in providers.iter().enumerate() {
            let pill = provider_pill(
                *p,
                self.selected_provider == *p,
                self.provider_buttons[i].clone(),
                ui_family,
            );
            provider_row = provider_row.with_child(
                Container::new(pill).with_padding(Padding::uniform(4.0)).finish(),
            );
        }

        // --- Inline bypass toggle ---
        let bypass_row = bypass_toggle_row(
            self.bypass_permissions,
            self.bypass_toggle_state.clone(),
            ui_family,
        );

        // --- Footer ---
        let cancel = footer_btn(
            "Cancel".to_string(),
            false,
            FooterAction::Close,
            self.cancel_button.clone(),
            ui_family,
        );
        let launch = footer_btn(
            format!(
                "Launch {} {}",
                self.selected_count,
                self.selected_provider.label()
            ),
            true,
            FooterAction::Launch,
            self.launch_button.clone(),
            ui_family,
        );

        let footer = Flex::row()
            .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(cancel)
            .with_child(launch)
            .finish();

        // --- Compact vertical stack ---
        let body = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(Container::new(title).with_padding_bottom(16.0).finish())
            .with_child(grid)
            .with_child(Container::new(Empty::new().finish()).with_padding_top(14.0).finish())
            .with_child(provider_row.finish())
            .with_child(Container::new(Empty::new().finish()).with_padding_top(14.0).finish())
            .with_child(bypass_row)
            .with_child(Container::new(Empty::new().finish()).with_padding_top(18.0).finish())
            .with_child(
                ConstrainedBox::new(footer)
                    .with_width(458.0)
                    .finish(),
            )
            .finish();

        let modal_shadow = DropShadow {
            color: ColorU::new(0, 0, 0, 150),
            offset: vec2f(0.0, 12.0),
            blur_radius: 36.0,
            spread_radius: 4.0,
        };

        let card = Container::new(body)
            .with_uniform_padding(26.0)
            .with_background(Fill::Solid(C_MODAL_BG))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(14.0)))
            .with_border(Border::all(1.0).with_border_fill(Fill::Solid(C_MODAL_BORDER)))
            .with_drop_shadow(modal_shadow)
            .finish();

        let card_constrained = ConstrainedBox::new(card).with_width(520.0).finish();

        Container::new(Align::new(card_constrained).finish())
            .with_background_color(C_BACKDROP)
            .with_corner_radius(app.windows().window_corner_radius())
            .finish()
    }
}

impl TypedActionView for AgentGroupWizard {
    type Action = AgentGroupWizardAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            AgentGroupWizardAction::SelectCount(count) => {
                if LAYOUT_COUNTS.contains(count) {
                    self.selected_count = *count;
                    ctx.notify();
                }
            }
            AgentGroupWizardAction::SelectProvider(provider) => {
                self.selected_provider = *provider;
                ctx.notify();
            }
            AgentGroupWizardAction::ToggleBypassPermissions => {
                self.bypass_permissions = !self.bypass_permissions;
                ctx.notify();
            }
            AgentGroupWizardAction::Launch => {
                let count = self.selected_count;
                let provider = self.selected_provider;
                let bypass_permissions = self.bypass_permissions;
                ctx.emit(AgentGroupWizardEvent::Launch {
                    count,
                    provider,
                    bypass_permissions,
                });
            }
            AgentGroupWizardAction::Close => {
                ctx.emit(AgentGroupWizardEvent::Close);
            }
        }
    }
}
