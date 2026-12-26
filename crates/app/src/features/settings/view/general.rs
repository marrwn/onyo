use super::*;

impl SettingsPage {
    pub(super) fn choose_avatar(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let Some(file) = rfd::AsyncFileDialog::new()
                .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                .pick_file()
                .await
            else {
                return;
            };
            if let Ok(path) = wallpaper::import(file.path()) {
                let path = path.to_string_lossy().into_owned();
                this.update(cx, |page, cx| {
                    page.edit(cx, move |s| s.ui.avatar = Some(path))
                })
                .ok();
            }
        })
        .detach();
    }

    pub(super) fn general(&self, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
        let picture = match &s.ui.avatar {
            Some(path) => img(PathBuf::from(path))
                .size(px(50.))
                .rounded_full()
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            // Without a picture: the first letter of the name.
            None => div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(50.))
                .rounded_full()
                .bg(rgb(p.accent))
                .text_color(rgb(p.on_accent()))
                .child(
                    s.ui.name
                        .chars()
                        .next()
                        .map_or("?".into(), |c| c.to_uppercase().to_string()),
                )
                .into_any_element(),
        };
        let upload = chip("upload", "Choose Picture...", true, p)
            .on_click(cx.listener(|this, _, _, cx| this.choose_avatar(cx)));
        let remove = chip("remove-avatar", "Remove", false, p)
            .on_click(cx.listener(|this, _, _, cx| this.edit(cx, |s| s.ui.avatar = None)));
        let name = if s.ui.name.is_empty() {
            "Your name"
        } else {
            &s.ui.name
        };
        let field = div()
            .id("name")
            .track_focus(&self.name_focus)
            .w(px(250.))
            .px_3()
            .py_2()
            .rounded_lg()
            .border_1()
            .border_color(rgba(0x80808055))
            .bg(rgba(0x80808018))
            .focus(|style| style.border_color(rgb(p.accent)))
            .child(name.to_string())
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let key = &event.keystroke;
                if key.modifiers.control || key.modifiers.platform {
                    return;
                }
                if key.key == "backspace" {
                    this.edit(cx, |s| {
                        s.ui.name.pop();
                    });
                } else if let Some(text) = key.key_char.clone() {
                    if text.chars().all(|c| !c.is_control()) {
                        this.edit(cx, |s| {
                            if s.ui.name.chars().count() < 32 {
                                s.ui.name.push_str(&text);
                            }
                        });
                    }
                }
            }));
        group(
            "Profile",
            vec![
                row(
                    p,
                    "Picture",
                    "Without one, the first letter of your name.",
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(picture)
                        .child(upload)
                        .child(remove),
                ),
                row(p, "Name", "How friends will see you in rooms.", field),
            ],
        )
    }
}
