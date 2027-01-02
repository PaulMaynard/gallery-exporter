use std::path::PathBuf;

use iced::{
    Element,
    Length::Fill,
    Subscription, Task,
    widget::{Column, button, row, text},
    window,
};
use minijinja::{Environment, Value};
use rfd::AsyncFileDialog;

use crate::{
    picker::{Picker, PickerMessage},
    settings::{load_settings, save_settings},
};

mod picker;
mod settings;

type Error = Box<dyn std::error::Error + Send + Sync + 'static>;

fn main() -> iced::Result {
    env_logger::init(); // Log to stderr (if you run with `RUST_LOG=debug`).

    iced::application(
        move || {
            (
                // it's ugly that the closures have to be up here. can this be fixed?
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
                ),
                load_settings(),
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
    last_error: ErrorState,
    dropped_file: Option<PathBuf>,
}

enum ErrorState {
    /// No error or success has occurred
    None,
    /// An error occured at or since last export
    Error(String),
    /// Last export was successful and no errors have occured
    Success,
}

#[derive(Debug, Clone)]
enum Message {
    ReportError(String),
    TemplateFile(PickerMessage),
    ImagesDir(PickerMessage),
    FileDropped(PathBuf),
    Run,
    ExportSuccess,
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
            last_error: ErrorState::None,
            dropped_file: None,
        }
    }

    fn update(&mut self, event: Message) -> Task<Message> {
        use Message::*;
        match event {
            ReportError(err) => self.last_error = ErrorState::Error(err),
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
            Run => {
                return Task::batch([
                    self.render_template(),
                    save_settings(
                        self.template_file.path.as_deref(),
                        self.images_dir.path.as_deref(),
                    ),
                ]);
            }
            ExportSuccess => self.last_error = ErrorState::Success,
        }
        Task::none()
    }
    fn view(&self) -> Column<'_, Message> {
        let mut col = Column::with_capacity(3).push(row![
            Element::from(self.template_file.view()).map(Message::TemplateFile),
            Element::from(self.images_dir.view()).map(Message::ImagesDir),
        ]);
        match &self.last_error {
            ErrorState::None => {}
            ErrorState::Error(err) => col = col.push(text(err).style(text::danger)),
            ErrorState::Success => col = col.push(text("Success!").style(text::success)),
        }

        let mut run = button("click me!").width(Fill);
        if self.template_file.path.is_some() && self.images_dir.path.is_some() {
            run = run.on_press(Message::Run);
        }

        col = col.push(run);

        col
    }
    fn subscription(&self) -> Subscription<Message> {
        use window::Event::*;
        window::events().filter_map(|(_id, event)| match event {
            FileDropped(path) => Some(Message::FileDropped(path)),
            _ => None,
        })
    }

    fn render_template(&self) -> Task<Message> {
        use Message::*;
        let env = self.env.clone();
        // This function should only be called when both files are loaded
        let Some(template_file) = self.template_file.path.clone() else {
            return Task::done(ReportError("no template file".to_string()));
        };
        let Some(images_dir) = self.images_dir.path.clone() else {
            return Task::done(ReportError("no images dir".to_string()));
        };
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

                let rendered = env.render_named_str(
                    &template_file.file_name().unwrap().to_string_lossy(),
                    &template,
                    Value::from_pairs([("images", images_list)]),
                )?;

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
            |res: Result<(), Error>| match res {
                Ok(_) => ExportSuccess,
                Err(e) => ReportError(e.to_string()),
            },
        )
    }
}
