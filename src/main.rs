use std::{borrow::Cow, io::ErrorKind, path::PathBuf, sync::Arc};

use iced::{
    Element,
    Length::Fill,
    Subscription, Task,
    alignment::Horizontal,
    event,
    widget::{Column, Container, button, column, container, mouse_area, row, space, text},
    window,
};
use minijinja::{Environment, Value};
use rfd::AsyncFileDialog;

fn main() -> iced::Result {
    env_logger::init(); // Log to stderr (if you run with `RUST_LOG=debug`).

    iced::application(
        || {
            State::new(
                Picker::new("Template file", || async {
                    AsyncFileDialog::new()
                        .add_filter("html", &["html"])
                        .set_directory(".")
                        .pick_file()
                        .await
                        .map(PathBuf::from)
                }),
                Picker::new("Images folder", || async {
                    AsyncFileDialog::new()
                        .set_directory(".")
                        .pick_folder()
                        .await
                        .map(PathBuf::from)
                }),
            )
        },
        State::update,
        State::view,
    )
    .subscription(State::subscription)
    .title("Gallery Generator")
    .window_size([600., 300.])
    .centered()
    .run()
}

struct State<F, G> {
    env: Environment<'static>,
    template_file: Picker<F>,
    images_dir: Picker<G>,
    last_error: Option<Arc<tokio::io::Error>>,
    dropped_file: Option<PathBuf>,
}

#[derive(Debug, Clone)]
enum Message {
    TemplateFile(PickerMessage),
    ImagesDir(PickerMessage),
    FileDropped(PathBuf),
    Run,
    ExportSuccess,
    ExportError(Arc<tokio::io::Error>),
}

impl<F, G, O, P> State<F, G>
where
    F: Fn() -> O,
    O: Future<Output = Option<PathBuf>> + Send + 'static,
    G: Fn() -> P,
    P: Future<Output = Option<PathBuf>> + Send + 'static,
{
    fn new(template_file: Picker<F>, images_dir: Picker<G>) -> Self {
        State {
            env: Environment::new(),
            template_file,
            images_dir,
            last_error: None,
            dropped_file: None,
        }
    }

    fn update(&mut self, event: Message) -> Task<Message> {
        use Message::*;
        match event {
            TemplateFile(PickerMessage::MouseMove) if let Some(file) = self.dropped_file.take() => {
                return Task::batch([
                    self.template_file.update(PickerMessage::PickedFile(file)),
                    self.template_file.update(PickerMessage::MouseMove),
                ])
                .map(TemplateFile);
            }
            TemplateFile(event) => {
                return self.template_file.update(event).map(TemplateFile);
            }
            ImagesDir(PickerMessage::MouseMove) if let Some(file) = self.dropped_file.take() => {
                return Task::batch([
                    self.images_dir.update(PickerMessage::PickedFile(file)),
                    self.images_dir.update(PickerMessage::MouseMove),
                ])
                .map(ImagesDir);
            }
            ImagesDir(event) => return self.images_dir.update(event).map(TemplateFile),
            // FileHovered => {}
            FileDropped(path) => self.dropped_file = Some(path),
            Run => return Task::batch([
                self.render_template()
                
            ],
            ExportSuccess => {} // do nothing
            ExportError(err) => self.last_error = Some(err.clone()),
        }
        Task::none()
    }
    fn view(&self) -> Column<'_, Message> {
        let mut col = Column::with_capacity(3).push(row![
            Element::from(self.template_file.view()).map(Message::TemplateFile),
            Element::from(self.images_dir.view()).map(Message::ImagesDir),
        ]);
        if let Some(err) = &self.last_error {
            col = col.push(text!("error: {err}").style(text::danger));
        }

        let mut run = button("click me!").width(Fill);
        if self.template_file.path.is_some() && self.images_dir.path.is_some() {
            run = run.on_press(Message::Run);
        }

        col = col.push(run);
        col
    }
    fn subscription(&self) -> Subscription<Message> {
        use event::Event::*;
        event::listen_with(|event, _, _| match event {
            Window(window::Event::FileDropped(path)) => Some(Message::FileDropped(path)),
            _ => None,
        })
    }

    fn render_template(&self) -> Task<Message> {
        use Message::*;
        let env = self.env.clone();
        // This function should only be called when both files are loaded
        let template_file = self.template_file.path.clone().expect("no template file");
        let images_dir = self.images_dir.path.clone().expect("no images dir");
        Task::perform(
            async move {
                let (template, mut images) = tokio::try_join!(
                    tokio::fs::read_to_string(&template_file),
                    tokio::fs::read_dir(&images_dir)
                )?;
                let mut images_list = vec![];
                while let Some(file) = images.next_entry().await? {
                    images_list.push(Value::from_pairs([
                        ("file", file.file_name().to_string_lossy()),
                        (
                            "name",
                            file.path()
                                .file_prefix()
                                .expect("what the fuck")
                                .to_string_lossy(),
                        ),
                    ]));
                }

                let rendered = env
                    .render_str(&template, Value::from_pairs([("images", images_list)]))
                    .map_err(|err| tokio::io::Error::new(ErrorKind::InvalidData, err))?;

                let dir = images_dir.parent().unwrap_or(&images_dir);

                let out_file = AsyncFileDialog::new()
                    .add_filter("html", &["html"])
                    .set_file_name("index.html")
                    .set_directory(dir)
                    .save_file()
                    .await;

                if let Some(out_file) = out_file {
                    tokio::fs::write(out_file.path(), rendered).await?
                }
                Ok(())
            },
            |res| match res {
                Ok(_) => ExportSuccess,
                Err(e) => ExportError(Arc::new(e)),
            },
        )
    }
}

struct Picker<F> {
    label: Cow<'static, str>,
    pub path: Option<PathBuf>,
    pick: F,
}

#[derive(Debug, Clone)]
enum PickerMessage {
    ButtonPressed,
    PickedFile(PathBuf),
    MouseMove,
}

impl<F, O> Picker<F>
where
    F: Fn() -> O,
    O: Future<Output = Option<PathBuf>> + Send + 'static,
{
    fn new(label: impl Into<Cow<'static, str>>, pick: F) -> Self {
        Self {
            label: label.into(),
            path: None,
            pick,
        }
    }

    fn update(&mut self, event: PickerMessage) -> Task<PickerMessage> {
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

    fn view(&self) -> Container<'_, PickerMessage> {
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
