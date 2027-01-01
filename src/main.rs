use std::{borrow::Cow, path::PathBuf};

use iced::{
    Element, Task,
    widget::{button, column, row, text},
};
use minijinja::{Environment, Value};
use rfd::AsyncFileDialog;

fn main() {
    env_logger::init(); // Log to stderr (if you run with `RUST_LOG=debug`).

    iced::application(
        || State {
            env: Environment::new(),
            template_file: Picker::new("Template file", "sample/template.html", || async {
                println!("picking...");
                AsyncFileDialog::new()
                    .add_filter("html", &["html"])
                    .set_directory(".")
                    .pick_file()
                    .await
                    .map(PathBuf::from)
            }),
            images_dir: Picker::new("Images folder", "sample/images", || async {
                AsyncFileDialog::new()
                    .set_directory(".")
                    .pick_folder()
                    .await
                    .map(PathBuf::from)
            }),
        },
        State::update,
        State::view,
    )
    .title("Gallery Generator")
    .centered()
    .run()
    .unwrap();
}

struct State<F, G> {
    env: Environment<'static>,
    template_file: Picker<F>,
    images_dir: Picker<G>,
}

#[derive(Debug, Clone)]
enum Message {
    TemplateFile(PickerMessage),
    ImagesDir(PickerMessage),
    Run,
    Exported,
}

impl<F, G, O, P> State<F, G>
where
    F: Fn() -> O,
    O: Future<Output = Option<PathBuf>> + Send + 'static,
    G: Fn() -> P,
    P: Future<Output = Option<PathBuf>> + Send + 'static,
{
    fn update(&mut self, event: Message) -> Task<Message> {
        use Message::*;
        match event {
            TemplateFile(event) => self.template_file.update(event).map(TemplateFile),
            ImagesDir(event) => self.images_dir.update(event).map(ImagesDir),
            Run => {
                let env = self.env.clone();
                let template_file = self.template_file.path.clone();
                let images_dir = self.images_dir.path.clone();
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
                                ("name", file.path().file_prefix().unwrap().to_string_lossy()),
                            ]));
                        }

                        let rendered = env
                            .render_str(&template, Value::from_pairs([("images", images_list)]))
                            .unwrap();

                        let dir = images_dir.parent().unwrap();

                        let out_file = AsyncFileDialog::new()
                            .add_filter("html", &["html"])
                            .set_file_name("index.html")
                            .set_directory(dir)
                            .save_file()
                            .await;

                        if let Some(out_file) = out_file {
                            tokio::fs::write(out_file.path(), rendered).await?
                        }
                        Ok::<_, tokio::io::Error>(())
                    },
                    |_| Exported,
                )
            }
            Exported => Task::none(), // do nothing
        }
    }
    fn view(&self) -> Element<'_, Message> {
        column![
            self.template_file.view().map(Message::TemplateFile),
            self.images_dir.view().map(Message::ImagesDir),
            button("click me!").on_press(Message::Run)
        ]
        .into()
    }
}

struct Picker<F> {
    label: Cow<'static, str>,
    pub path: PathBuf,
    pick: F,
}

#[derive(Debug, Clone)]
enum PickerMessage {
    ButtonPressed,
    PickedFile(PathBuf),
}

impl<F, O> Picker<F>
where
    F: Fn() -> O,
    O: Future<Output = Option<PathBuf>> + Send + 'static,
{
    fn new(label: impl Into<Cow<'static, str>>, path: impl Into<PathBuf>, pick: F) -> Self {
        Self {
            label: label.into(),
            path: path.into(),
            pick,
        }
    }

    fn update(&mut self, event: PickerMessage) -> Task<PickerMessage> {
        use PickerMessage::*;
        match event {
            ButtonPressed => {
                return Task::future((self.pick)()).and_then(|path| Task::done(PickedFile(path)));
            }
            PickedFile(path) => self.path = path,
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, PickerMessage> {
        row![
            text(&self.label),
            button("Choose file").on_press(PickerMessage::ButtonPressed),
            text(self.path.to_string_lossy())
        ]
        .into()
    }
}
