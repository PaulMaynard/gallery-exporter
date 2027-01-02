use std::{borrow::Cow, path::PathBuf};

use iced::{
    Length::Fill,
    Task,
    alignment::Horizontal,
    widget::{Container, button, column, container, mouse_area, space, text},
};

pub struct Picker<F> {
    label: Cow<'static, str>,
    pub path: Option<PathBuf>,
    pick: F,
}

#[derive(Debug, Clone)]
pub enum PickerMessage {
    ButtonPressed,
    PickedFile(PathBuf),
    MouseMove,
}

impl<F, O> Picker<F>
where
    F: Fn() -> O,
    O: Future<Output = Option<PathBuf>> + Send + 'static,
{
    pub fn new(label: impl Into<Cow<'static, str>>, pick: F) -> Self {
        Self {
            label: label.into(),
            path: None,
            pick,
        }
    }

    pub fn update(&mut self, event: PickerMessage) -> Task<PickerMessage> {
        use PickerMessage::*;
        match event {
            ButtonPressed => {
                return Task::future((self.pick)()).and_then(|path| Task::done(PickedFile(path)));
            }
            PickedFile(path) => self.path = Some(path),
            MouseMove => {} // We do nothing with this, it's a dispatch for the parent window
        }
        Task::none()
    }

    pub fn view(&self) -> Container<'_, PickerMessage> {
        use PickerMessage::*;
        container(
            mouse_area(
                column![
                    text(&self.label),
                    space::vertical(),
                    button("Choose file").on_press(ButtonPressed),
                    text(
                        self.path
                            .as_ref()
                            .map(|p| p.to_string_lossy())
                            .unwrap_or("<no file>".into())
                    )
                ]
                .align_x(Horizontal::Center)
                .width(Fill)
                .height(Fill),
            )
            .on_move(|_| MouseMove)
            .on_press(ButtonPressed),
        )
        .style(|theme| {
            let base = container::bordered_box(theme);
            let mut border = base.border.width(4).rounded(0);
            if self.path.is_some() {
                border = border.color(theme.palette().success);
            }
            container::Style { border, ..base }
        })
    }
}
