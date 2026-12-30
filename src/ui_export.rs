//! The export window: what goes into the package, what stays out and why, and whether the map may
//! be passed on. The same page shows a finished package somebody sent.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc;

use egui::{Color32, RichText};

use crate::dialogs::FileDialog;
use crate::doc::Document;
use crate::editor::Editor;
use crate::export::approval::{self, Checked, Folder, Known, Why};
use crate::export::{Job, Plan};
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::install::Roots;
use crate::theme::pal;
use crate::ui::{check, prop_row};

enum Done {
    Written(anyhow::Result<(PathBuf, Checked)>),
    Checked(anyhow::Result<(PathBuf, Checked)>),
}

#[derive(Default)]
pub struct ExportWindow {
    pub open: bool,
    plan: Option<Plan>,
    known: Option<std::sync::Arc<Known>>,
    mine: BTreeSet<String>,
    author: String,
    link: String,
    /// The package looked through last: where it is, and whether it was just made.
    checked: Option<(PathBuf, Checked, bool)>,
    working: Option<mpsc::Receiver<Done>>,
    /// Export was pressed: the map is saved first (`App`), then `export`.
    pub go: bool,
}

fn size(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6)
}

impl ExportWindow {
    /// For the map as it is saved.
    pub fn start(&mut self, doc: &Document, roots: &Roots, author: &str) {
        let known = std::sync::Arc::new(Known::here());
        *self = ExportWindow { open: true, author: author.to_string(), working: self.working.take(), ..Default::default() };
        self.plan = Some(crate::export::for_sharing(doc, roots, &self.mine, &known));
        self.known = Some(known);
    }

    /// Ask for a package and look through it.
    pub fn check_file(&mut self, ctx: &egui::Context) {
        let Some(p) = FileDialog::new().add_filter("zip", &["zip"]).set_title(tr("Check a map package…", "Проверить пакет карты…").trim_end_matches('…')).pick_file() else { return };
        self.check_path(ctx, p);
    }

    pub fn check_path(&mut self, ctx: &egui::Context, p: PathBuf) {
        self.open = true;
        self.plan = None;
        self.checked = None;
        let known = self.known.get_or_insert_with(|| std::sync::Arc::new(Known::here())).clone();
        self.run(ctx, move || Done::Checked(approval::check_package(&p, &known).map(|c| (p, c))));
    }

    fn run(&mut self, ctx: &egui::Context, work: impl FnOnce() -> Done + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
        self.working = Some(rx);
    }

    pub fn export(&mut self, ctx: &egui::Context, ed: &mut Editor, roots: &Roots) {
        let (Some(doc), Some(plan), Some(known)) = (&ed.doc, &self.plan, self.known.clone()) else { return };
        let folder = plan.map.rsplit('\\').next().unwrap_or("map").to_string();
        let Some(out) = FileDialog::new().add_filter("zip", &["zip"]).set_file_name(format!("{folder}.zip")).set_title(tr("Export the map for sharing", "Экспорт карты для обмена")).save_file() else { return };
        // (the author's word goes into the folders first: it travels with them)
        if let Err(e) = approval::write_words(&plan.files, &format!("{}\\global.cfg", plan.map), &self.mine, &self.author, &self.link) {
            ed.error(format!("{}: {e}", tr("Could not export", "Не удалось экспортировать")));
            return;
        }
        let plan = crate::export::for_sharing(doc, roots, &BTreeSet::new(), &known);
        let job = Job::new(doc, plan);
        self.run(ctx, move || {
            // (looked through as anybody else's would be: what is shown is what is in the file)
            Done::Written(job.write(&out).and_then(|_| approval::check_package(&out, &known)).map(|c| (out, c)))
        });
    }

    pub fn window(&mut self, ctx: &egui::Context, ed: &mut Editor) {
        match self.working.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(done)) => {
                self.working = None;
                let (r, made) = match done {
                    Done::Written(r) => (r, true),
                    Done::Checked(r) => (r, false),
                };
                match r {
                    Ok((p, c)) => {
                        if made {
                            ed.toast(format!("{} {} ({})", tr("Exported:", "Экспортировано:"), p.display(), size(std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0))));
                        }
                        self.checked = Some((p, c, made));
                    }
                    Err(e) if made => ed.error(format!("{}: {e}", tr("Could not export", "Не удалось экспортировать"))),
                    Err(e) => ed.error(format!("{}: {e}", tr("The package could not be read", "Не удалось прочитать пакет"))),
                }
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => self.working = None,
            _ => {}
        }
        if !self.open {
            return;
        }
        let mut open = true;
        let title = if self.plan.is_some() && self.checked.is_none() { tr("Export the map for sharing", "Экспорт карты для обмена") } else { tr("Check a map package…", "Проверить пакет карты…").trim_end_matches('…') };
        egui::Window::new(icons::labelled(Icon::Share, title)).id(egui::Id::new("export window")).open(&mut open).default_pos([330.0, 70.0]).default_size([520.0, 560.0]).resizable(true).show(ctx, |ui| {
            if self.working.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("Reading every file…", "Читаем все файлы…"));
                });
                return;
            }
            if let Some((p, c, _)) = &self.checked {
                egui::ScrollArea::vertical().auto_shrink([false, true]).max_height(ui.available_height() - 40.0).show(ui, |ui| package(ui, p, c));
                ui.separator();
                if ui.button(icons::labelled(Icon::Open, tr("Check a map package…", "Проверить пакет карты…"))).clicked() {
                    self.check_file(ctx);
                }
            } else if self.plan.is_some() {
                self.page(ui, ctx);
            }
        });
        self.open = open;
    }

    fn page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let Some(plan) = self.plan.as_mut() else { return };
        let map = approval::group_of(&format!("{}\\global.cfg", plan.map));
        let mut again = false;
        egui::ScrollArea::vertical().auto_shrink([false, true]).max_height(ui.available_height() - 44.0).show(ui, |ui| {
            match plan.map_kept() {
                None => banner(ui, true, tr("Ready to be passed on", "Можно передавать другим"), tr("Servers and players that go by openOMSI's rules accept it.", "Серверы и игроки, которые следуют правилам openOMSI, её примут.")),
                Some(Why::NoWord) => banner(ui, false, tr("Not ready yet", "Ещё не готово"), tr("Say below that the map is yours. Without that no server passes it on.", "Укажите ниже, что карта ваша. Без этого серверы её не передают.")),
                Some(w) => banner(ui, false, tr("May not be passed on", "Передавать нельзя"), &w.text()),
            }
            if matches!(plan.map_kept(), Some(Why::NoWord)) || self.mine.contains(&map) {
                let mut yes = self.mine.contains(&map);
                if check(ui, &mut yes, tr("I made this map, and others may pass it on", "Я автор карты и разрешаю передавать её другим")).changed() {
                    if yes {
                        self.mine.insert(map.clone());
                    } else {
                        self.mine.remove(&map);
                    }
                    again = true;
                }
                egui::Grid::new("export author").num_columns(2).show(ui, |ui| {
                    prop_row(ui, tr("Author", "Автор"), |ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.author).desired_width(260.0));
                    });
                    prop_row(ui, tr("Web page", "Страница"), |ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.link).hint_text("https://…").desired_width(260.0));
                    });
                });
            }
            ui.add_space(8.0);
            let goes: Vec<&Folder> = plan.folders.iter().filter(|(g, f)| f.kept.is_none() || **g == map).map(|(_, f)| f).collect();
            let bytes: u64 = goes.iter().map(|f| f.bytes).sum();
            ui.label(RichText::new(format!("{} ({})", tr("In the package", "В пакете"), size(bytes))).strong());
            for (g, f) in plan.folders.iter().filter(|(g, f)| f.kept.is_none() || **g == map) {
                ui.horizontal(|ui| {
                    if *g != map && self.mine.contains(g) {
                        let mut yes = true;
                        if check(ui, &mut yes, "").on_hover_text(tr("I made this", "Это сделал(а) я")).changed() {
                            self.mine.remove(g);
                            again = true;
                        }
                    }
                    folder(ui, f, true);
                });
            }
            if plan.unused > 0 {
                ui.label(RichText::new(format!("{} {}", plan.unused, tr("files the map does not use are left behind", "файлов, которые карта не использует, не войдут"))).small().color(pal().text_dim));
            }
            let out: Vec<(String, Folder)> = plan.folders.iter().filter(|(g, f)| f.kept.is_some() && **g != map).map(|(g, f)| (g.clone(), f.clone())).collect();
            if !out.is_empty() {
                ui.add_space(8.0);
                ui.label(RichText::new(tr("Left out: players install these themselves", "Не войдут: игроки ставят их сами")).strong());
                ui.label(RichText::new(tr("Tick only what you made yourself. For the rest, ask the author to put an openomsi-share.txt into the folder.", "Отмечайте только своё. По остальному попросите автора положить в папку openomsi-share.txt.")).small().color(pal().text_dim));
                for (g, f) in &out {
                    ui.horizontal(|ui| {
                        if f.kept == Some(Why::NoWord) {
                            let mut yes = false;
                            if check(ui, &mut yes, "").on_hover_text(tr("I made this", "Это сделал(а) я")).changed() {
                                self.mine.insert(g.clone());
                                again = true;
                            }
                        }
                        folder(ui, f, false);
                    });
                }
            }
            if !plan.paid.is_empty() {
                ui.add_space(8.0);
                ui.label(RichText::new(tr("Paid add-ons from Steam each player needs", "Платные дополнения из Steam, нужные каждому")).strong());
                for f in &plan.paid {
                    ui.label(f);
                }
            }
            if !plan.missing.is_empty() {
                ui.add_space(8.0);
                egui::CollapsingHeader::new(RichText::new(format!("{} {}", plan.missing.len(), tr("files the map names were not found: the readme lists them", "файлов, которые называет карта, не найдено: они перечислены в readme"))).color(pal().warn)).id_salt("export missing").show(ui, |ui| {
                    for f in plan.missing.iter().take(300) {
                        ui.label(RichText::new(f).small());
                    }
                });
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            self.go |= ui.button(icons::labelled(Icon::Share, tr("Export…", "Экспорт…"))).clicked();
            if ui.button(icons::labelled(Icon::Open, tr("Check a map package…", "Проверить пакет карты…"))).clicked() {
                self.check_file(ctx);
            }
        });
        if again {
            if let (Some(p), Some(k)) = (self.plan.as_mut(), &self.known) {
                p.folders = approval::judge_files(&p.files, &self.mine, k);
            }
        }
    }
}

fn banner(ui: &mut egui::Ui, good: bool, title: &str, text: &str) {
    let c = if good { Color32::from_rgb(46, 160, 90) } else { pal().warn };
    egui::Frame::new().stroke(egui::Stroke::new(1.0, c)).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.scope(|ui| {
            ui.visuals_mut().override_text_color = Some(c);
            ui.label(icons::labelled(if good { Icon::Verified } else { Icon::Warning }, title));
        });
        if !text.is_empty() {
            ui.label(text);
        }
    });
    ui.add_space(6.0);
}

fn folder(ui: &mut egui::Ui, f: &Folder, goes: bool) {
    ui.vertical(|ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(&f.name);
            ui.label(RichText::new(format!("{} · {}", f.files, size(f.bytes))).small().color(pal().text_dim));
            if !f.author.is_empty() {
                ui.label(RichText::new(&f.author).small().color(pal().text_dim));
            }
            if !f.link.is_empty() {
                ui.hyperlink_to(RichText::new(tr("Web page", "Страница")).small(), &f.link);
            }
        });
        if let (Some(w), false) = (&f.kept, goes) {
            ui.label(RichText::new(w.text()).small().color(pal().warn));
        }
    });
}

/// A finished package.
fn package(ui: &mut egui::Ui, path: &std::path::Path, c: &Checked) {
    if c.approved() {
        banner(ui, true, tr("Ready to be passed on", "Можно передавать другим"), tr("Servers and players that go by openOMSI's rules accept it.", "Серверы и игроки, которые следуют правилам openOMSI, её примут."));
    } else {
        banner(ui, false, tr("May not be passed on", "Передавать нельзя"), "");
    }
    ui.label(RichText::new(&c.name).strong());
    ui.label(RichText::new(format!("{} · {} {} · {}", path.file_name().unwrap_or_default().to_string_lossy(), c.files, tr("files", "файлов"), size(c.bytes))).small());
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("SHA-256 {}…", &c.sha256[..16.min(c.sha256.len())])).small().monospace());
        if icons::small(ui, Icon::Copy, tr("Copy", "Копировать")).clicked() {
            ui.ctx().copy_text(c.sha256.clone());
        }
    });
    ui.add_space(6.0);
    for p in c.problems.iter().take(200) {
        ui.label(RichText::new(p.text()).color(pal().warn));
    }
    for f in &c.folders {
        folder(ui, f, f.kept.is_none());
    }
    if !c.listed {
        ui.label(RichText::new(tr("Not exported with Tramo: whether it was changed since cannot be told.", "Экспортировано не в Tramo: нельзя узнать, менялся ли пакет.")).small().color(pal().text_dim));
    }
    if !c.code.is_empty() {
        ui.add_space(6.0);
        ui.label(RichText::new(tr("Scripts: read them before you approve the map", "Скрипты: прочтите их, прежде чем одобрить карту")).strong());
        for f in &c.code {
            ui.label(RichText::new(f).small());
        }
    }
    if !c.left_out.is_empty() {
        ui.add_space(6.0);
        ui.label(RichText::new(tr("Left out: players install these themselves", "Не войдут: игроки ставят их сами")).strong());
        for f in &c.left_out {
            ui.label(RichText::new(f).small());
        }
    }
    ui.add_space(6.0);
    ui.label(RichText::new(tr("The authors' files are statements, not proofs. Paid add-ons are only recognised if this computer has them.", "Файлы авторов — это заявления, а не доказательства. Платные дополнения распознаются, только если они есть на этом компьютере.")).small().color(pal().text_dim));
}
