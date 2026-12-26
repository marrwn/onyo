use super::*;

impl SettingsPage {
    pub(super) fn check_updates(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.update,
            UpdateState::Checking | UpdateState::Downloading
        ) {
            return;
        }
        self.update = UpdateState::Checking;
        cx.notify();
        let task = cx.background_executor().spawn(async { update::check() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |page, cx| {
                page.update = match result {
                    Ok(Some(release)) => UpdateState::Available(release),
                    Ok(None) => UpdateState::UpToDate,
                    Err(e) => UpdateState::Failed(format!("Could not check: {e}")),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn install_update(&mut self, cx: &mut Context<Self>) {
        let UpdateState::Available(release) = &self.update else {
            return;
        };
        let release = release.clone();
        self.update = UpdateState::Downloading;
        cx.notify();
        let task = cx
            .background_executor()
            .spawn(async move { update::download_and_launch(&release) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |page, cx| match result {
                // The installer replaces our files, so get out of its way.
                Ok(()) => cx.quit(),
                Err(e) => {
                    page.update = UpdateState::Failed(format!("Update failed: {e}"));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn changelog(&self, p: Palette) -> Div {
        let mut body = div().flex().flex_col().gap_6();
        for entry in update::changelog() {
            let mut card = column()
                .p_5()
                .rounded_xl()
                .border_1()
                .border_color(rgba(0x80808033))
                .child(div().font_weight(FontWeight::BOLD).child(entry.title));
            for line in entry.lines {
                card = match line.strip_prefix("### ") {
                    Some(title) => {
                        card.child(div().text_color(rgb(p.muted_text)).child(title.to_string()))
                    }
                    None => card.child(div().child(line)),
                };
            }
            body = body.child(card);
        }
        body
    }

    pub(super) fn about(&self, cx: &mut Context<Self>, p: Palette) -> Div {
        let status: String = match &self.update {
            UpdateState::Idle => "Not checked yet.".into(),
            UpdateState::Checking => "Checking...".into(),
            UpdateState::UpToDate => "You have the latest version.".into(),
            UpdateState::Available(r) => format!("Version {} is available.", r.version),
            UpdateState::Downloading => "Downloading...".into(),
            UpdateState::Failed(e) => e.clone(),
        };
        let mut buttons = div().flex().gap_2().child(
            chip("check", "Check for updates", true, p)
                .on_click(cx.listener(|this, _, _, cx| this.check_updates(cx))),
        );
        if matches!(self.update, UpdateState::Available(_)) {
            buttons = buttons.child(
                chip("install", "Install and restart", true, p)
                    .on_click(cx.listener(|this, _, _, cx| this.install_update(cx))),
            );
        }
        let website = chip("website", "Website", true, p).on_click(|_, _, cx| cx.open_url(WEBSITE));
        let github = chip("github", "GitHub", true, p)
            .on_click(|_, _, cx| cx.open_url(&format!("https://github.com/{REPO}")));
        column()
            .gap_6()
            .child(
                column()
                    .items_center()
                    .child(img("studyroom/logo.png").size(px(96.)))
                    .child(div().text_size(px(24.)).child("Onyo"))
                    .child(
                        div()
                            .text_color(rgb(p.muted_text))
                            .child(format!("Version {VERSION}")),
                    ),
            )
            .child(group(
                "About",
                vec![
                    row(p, "Updates", status, buttons),
                    row(
                        p,
                        "Links",
                        "Project pages.",
                        div().flex().gap_2().child(website).child(github),
                    ),
                ],
            ))
    }
}
