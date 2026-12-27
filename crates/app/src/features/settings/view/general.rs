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
        let mut avatar = Avatar::new().with_size(px(50.)).rounded(px(25.));
        if let Some(path) = &s.ui.avatar {
            avatar = avatar.src(PathBuf::from(path));
        } else {
            let initial =
                s.ui.name
                    .chars()
                    .next()
                    .map_or("?".to_string(), |c| c.to_uppercase().to_string());
            avatar = avatar.name(initial);
        }

        let upload = chip("upload", "Choose Picture...", true, p)
            .on_click(cx.listener(|this, _, _, cx| this.choose_avatar(cx)));
        let remove = chip("remove-avatar", "Remove", false, p)
            .on_click(cx.listener(|this, _, _, cx| this.edit(cx, |s| s.ui.avatar = None)));

        group(
            "Profile",
            vec![
                row(
                    p,
                    "Picture",
                    "Without one, the first letter of your name.",
                    h_flex()
                        .items_center()
                        .gap_3()
                        .child(avatar)
                        .child(upload)
                        .child(remove),
                ),
                row(
                    p,
                    "Name",
                    "How friends will see you in rooms.",
                    h_flex().w(px(250.)).child(Input::new(&self.name_input)),
                ),
            ],
        )
    }
}
