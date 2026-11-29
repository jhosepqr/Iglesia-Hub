//! Ventana de la consola. Pinta [`crate::state::ConsoleState`] y nada más.
//! No hay motor, ni cola, ni frames.

use gpui::{
    AnyElement, App, Application, Bounds, Context, FocusHandle, KeyDownEvent, MouseButton,
    MouseDownEvent, TitlebarOptions, Window, WindowBounds, WindowOptions, div, prelude::*, px, rgb,
    size,
};

use crate::state::{ConsoleState, Monitor};

const CANVAS: u32 = 0x12141a;
const PANEL: u32 = 0x1c1f27;
const CARD: u32 = 0x262a33;
const LINE: u32 = 0x3a3f4a;
const TEXT: u32 = 0xf2f3f5;
const MUTED: u32 = 0xa8aeb8;
const PREVIEW: u32 = 0xd4a24c;
const PROGRAM: u32 = 0xc4453c;
const INK: u32 = 0x12141a;

const FADERS: &[(&str, f32)] = &[("Pista", 0.72), ("Micrófono", 0.46), ("Ambiente", 0.3)];
const METER: &[f32] = &[0.58, 0.86];
const TRACK: f32 = 160.0;

pub struct Console {
    state: ConsoleState,
    focus: FocusHandle,
    armed: bool,
}

pub fn run() {
    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Iglesia Hub".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, cx| cx.new(Console::new),
        )
        .expect("abrir la ventana de la consola");
        cx.activate(true);
    });
}

impl Console {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            state: ConsoleState::demo(),
            focus: cx.focus_handle(),
            armed: false,
        }
    }

    fn arm(&mut self, window: &mut Window) {
        if self.armed {
            return;
        }
        self.armed = true;
        let focus = self.focus.clone();
        window.on_next_frame(move |window, _| {
            focus.focus(window);
        });
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let moved = match event.keystroke.key.as_str() {
            "left" => self.state.preview_prev(),
            "right" => self.state.preview_next(),
            _ => false,
        };
        if moved {
            self.focus.focus(window);
            cx.notify();
        }
    }

    fn on_card(
        &mut self,
        index: usize,
        clicks: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if clicks >= 2 {
            self.state.send(index);
        } else {
            self.state.select(index);
        }
        self.focus.focus(window);
        cx.notify();
    }

    fn on_take(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.take();
        self.focus.focus(window);
        cx.notify();
    }

    fn on_clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.clear();
        self.focus.focus(window);
        cx.notify();
    }
}

impl Render for Console {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.arm(window);
        let header = self.header();
        let stage = self.stage(cx);
        let audio = audio_column();
        div()
            .id("consola")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|console, event: &KeyDownEvent, window, cx| {
                console.on_key(event, window, cx);
            }))
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(CANVAS))
            .text_color(rgb(TEXT))
            .text_size(px(18.))
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .gap(px(24.))
                    .p(px(24.))
                    .child(stage)
                    .child(audio),
            )
    }
}

impl Console {
    fn header(&self) -> AnyElement {
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .h(px(72.))
            .px(px(24.))
            .gap(px(16.))
            .bg(rgb(PANEL))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(
                div()
                    .text_size(px(30.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .child("Iglesia Hub"),
            )
            .child(
                div()
                    .text_size(px(22.))
                    .text_color(rgb(MUTED))
                    .child("Culto del domingo"),
            )
            .child(
                div()
                    .text_size(px(18.))
                    .text_color(rgb(MUTED))
                    .child("prototipo · sin motor"),
            )
            .into_any_element()
    }

    fn stage(&self, cx: &mut Context<Self>) -> AnyElement {
        let preview = monitor("PREVIEW", PREVIEW, &self.state.preview_monitor());
        let program = monitor("PROGRAMA", PROGRAM, &self.state.program_monitor());
        let cards = self.cards(cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .gap(px(24.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(24.))
                    .child(preview)
                    .child(program),
            )
            .child(self.actions(cx))
            .child(
                div()
                    .text_size(px(18.))
                    .text_color(rgb(MUTED))
                    .child("← y → cambian la diapositiva de la previa"),
            )
            .child(cards)
            .into_any_element()
    }

    fn actions(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(16.))
            .child(action_button(
                "mandar",
                "Mandar a programa",
                PREVIEW,
                INK,
                cx.listener(|console, _: &MouseDownEvent, window, cx| {
                    console.on_take(window, cx);
                }),
            ))
            .child(action_button(
                "negro",
                "Negro/Limpiar",
                CARD,
                PROGRAM,
                cx.listener(|console, _: &MouseDownEvent, window, cx| {
                    console.on_clear(window, cx);
                }),
            ))
            .into_any_element()
    }

    fn cards(&self, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.state.preview_slot().map(|slot| slot.show);
        let on_air = self.state.program_slot().map(|slot| slot.show);
        let cards: Vec<_> = self
            .state
            .shows()
            .iter()
            .enumerate()
            .map(|(index, show)| {
                (
                    index,
                    show.title().to_string(),
                    show.playback().len(),
                    selected == Some(index),
                    on_air == Some(index),
                )
            })
            .collect();
        let cards = cards
            .into_iter()
            .map(|(index, title, count, selected, on_air)| {
                self.card(index, title, count, selected, on_air, cx)
            });
        div()
            .id("fuentes")
            .flex_1()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_start()
                    .gap(px(16.))
                    .children(cards),
            )
            .into_any_element()
    }

    fn card(
        &self,
        index: usize,
        title: String,
        count: usize,
        selected: bool,
        on_air: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let border = if selected { PREVIEW } else { LINE };
        let mut card = div()
            .id(("fuente", index))
            .w(px(300.))
            .min_h(px(132.))
            .flex_shrink_0()
            .p(px(16.))
            .gap(px(8.))
            .flex()
            .flex_col()
            .justify_center()
            .rounded_md()
            .cursor_pointer()
            .bg(rgb(CARD))
            .border_2()
            .border_color(rgb(border))
            .child(
                div()
                    .text_size(px(28.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(18.))
                    .text_color(rgb(MUTED))
                    .child(cuenta(count)),
            );
        if on_air {
            card = card.child(
                div()
                    .text_size(px(18.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(PROGRAM))
                    .child("AL AIRE"),
            );
        }
        card.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |console, event: &MouseDownEvent, window, cx| {
                console.on_card(index, event.click_count, window, cx);
            }),
        )
        .into_any_element()
    }
}

fn action_button(
    id: &'static str,
    label: &'static str,
    background: u32,
    foreground: u32,
    on_click: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .min_h(px(56.))
        .px(px(24.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .cursor_pointer()
        .bg(rgb(background))
        .border_2()
        .border_color(rgb(if background == CARD {
            PROGRAM
        } else {
            background
        }))
        .text_size(px(22.))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(rgb(foreground))
        .child(label)
        .on_mouse_down(MouseButton::Left, on_click)
        .into_any_element()
}

fn monitor(label: &'static str, accent: u32, content: &Monitor) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .gap(px(12.))
        .child(
            div()
                .text_size(px(28.))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(rgb(accent))
                .child(label),
        )
        .child(widescreen(frame(accent, content)))
        .into_any_element()
}

fn widescreen(mut frame: gpui::Div) -> gpui::Div {
    frame.style().aspect_ratio = Some(16.0 / 9.0);
    frame.w_full().min_h(px(220.))
}

fn frame(accent: u32, content: &Monitor) -> gpui::Div {
    let fill = match content {
        Monitor::Black => CANVAS,
        Monitor::Empty | Monitor::Slide { .. } => PANEL,
    };
    div()
        .w_full()
        .bg(rgb(fill))
        .border_2()
        .border_color(rgb(accent))
        .rounded_md()
        .overflow_hidden()
        .p(px(24.))
        .child(frame_body(content))
}

fn frame_body(content: &Monitor) -> AnyElement {
    match content {
        Monitor::Empty => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .text_size(px(28.))
                    .text_color(rgb(MUTED))
                    .child("Elegí una fuente"),
            )
            .into_any_element(),
        Monitor::Black => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .text_size(px(32.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(PROGRAM))
                    .child("NEGRO"),
            )
            .into_any_element(),
        Monitor::Slide {
            title,
            group,
            lines,
            index,
            count,
        } => {
            let mut text = div().flex().flex_col().gap(px(8.)).child(
                div()
                    .text_size(px(30.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(title.clone()),
            );
            if !group.is_empty() {
                text = text.child(
                    div()
                        .text_size(px(18.))
                        .text_color(rgb(MUTED))
                        .child(group.clone()),
                );
            }
            for line in lines {
                text = text.child(div().text_size(px(26.)).child(line.clone()));
            }
            let position = if *count == 0 {
                String::new()
            } else {
                format!("{} / {}", index + 1, count)
            };
            div()
                .size_full()
                .flex()
                .flex_col()
                .justify_between()
                .gap(px(12.))
                .child(text)
                .child(
                    div()
                        .text_size(px(18.))
                        .text_color(rgb(MUTED))
                        .child(position),
                )
                .into_any_element()
        }
    }
}

fn audio_column() -> AnyElement {
    let faders = FADERS
        .iter()
        .map(|(name, level)| fader(name, *level))
        .collect::<Vec<_>>();
    div()
        .id("audio")
        .w(px(280.))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap(px(24.))
        .p(px(24.))
        .bg(rgb(PANEL))
        .border_2()
        .border_color(rgb(LINE))
        .rounded_md()
        .child(
            div()
                .text_size(px(28.))
                .font_weight(gpui::FontWeight::BOLD)
                .child("Audio"),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_end()
                .gap(px(16.))
                .children(faders)
                .child(meter()),
        )
        .child(
            div()
                .text_size(px(18.))
                .text_color(rgb(MUTED))
                .child("Niveles de mentira"),
        )
        .into_any_element()
}

fn fader(name: &str, level: f32) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.))
        .flex_1()
        .child(div().text_size(px(18.)).child(name.to_string()))
        .child(track(level, PREVIEW, px(28.)))
        .into_any_element()
}

fn meter() -> AnyElement {
    let bars = METER.iter().map(|level| {
        let color = if *level > 0.75 { PROGRAM } else { PREVIEW };
        track(*level, color, px(12.))
    });
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.))
        .child(
            div()
                .text_size(px(18.))
                .text_color(rgb(MUTED))
                .child("medidor"),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_end()
                .gap(px(4.))
                .children(bars),
        )
        .into_any_element()
}

fn track(level: f32, color: u32, width: gpui::Pixels) -> AnyElement {
    let clamped = level.clamp(0.0, 1.0);
    div()
        .w(width)
        .h(px(TRACK))
        .bg(rgb(CANVAS))
        .rounded_md()
        .flex()
        .flex_col()
        .justify_end()
        .child(div().w_full().h(px(TRACK * clamped)).bg(rgb(color)))
        .into_any_element()
}

fn cuenta(count: usize) -> String {
    if count == 1 {
        "1 diapositiva".to_string()
    } else {
        format!("{count} diapositivas")
    }
}
