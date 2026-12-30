//! File > Multiplayer: host the map open now or join one, who is in, the address to give
//! out, a chat.

use egui::{Color32, RichText};
use openmapper_collab::Role;

use crate::collab::{Collab, TunnelState, MIN_PASSWORD};
use crate::editor::Editor;
use crate::i18n::{tr, trc};
use crate::icons::{self, Icon};
use crate::theme::pal;


pub fn window(ctx: &egui::Context, c: &mut Collab, ed: &mut Editor) {
    if !c.open {
        return;
    }
    let mut open = c.open;
    egui::Window::new(icons::labelled(Icon::People, tr("Multiplayer"))).id(egui::Id::new("collab window")).open(&mut open).default_pos([380.0, 110.0]).default_width(360.0).resizable(true).show(ctx, |ui| {
        if c.live().is_some() {
            live(ui, c, ed);
        } else if c.joining() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("Joining… (a big map takes a while to come)"));
            });
            if ui.button(tr("Cancel")).clicked() {
                c.cancel_join();
            }
        } else {
            start(ui, c, ed);
        }
        if let Some(e) = &c.error {
            ui.colored_label(pal().warn, e);
        }
    });
    c.open = open;
}

fn start(ui: &mut egui::Ui, c: &mut Collab, ed: &mut Editor) {
    if let Some(doc) = ed.doc.as_mut() {
        if ui.button(icons::labelled(Icon::Backup, tr("Recover a conflicting edit…"))).clicked() {
            if let Some(path) = crate::dialogs::FileDialog::new().set_directory(doc.dir.join("openMapper").join("conflicts")).add_filter("openMapper recovery", &["json"]).pick_file() {
                match crate::collab::recovery::restore(&path, doc, &mut ed.history) {
                    Ok(()) => {
                        ed.selected = None;
                        ed.also.clear();
                        ed.hover = None;
                        ed.toast(tr("Recovered your edit; undo is available"));
                    }
                    Err(e) => ed.error(e.to_string()),
                }
            }
        }
    }
    ui.label(RichText::new(tr("Edit one map together: one of you hosts it, the others join. Roads, objects, ground and paint are shared as they are made; the timetable, the traffic and the descriptions stay the host's, and the host saves the map. The junctions and road types you make come along; everybody needs the same mods installed.")).small().color(pal().text_dim));
    ui.add_space(4.0);
    egui::Grid::new("collab who").num_columns(2).show(ui, |ui| {
        ui.label(tr("Your name"));
        ui.add(egui::TextEdit::singleline(&mut c.name).char_limit(32).desired_width(200.0));
        ui.end_row();
        ui.label(tr("Password"));
        ui.add(egui::TextEdit::singleline(&mut c.password).password(true).desired_width(200.0));
        ui.end_row();
    });
    ui.separator();
    ui.heading(tr("Host this map"));
    crate::theme::tick(ui, &mut c.lan, tr("Others on this network can join"));
    crate::theme::tick(ui, &mut c.internet, tr("Others anywhere can join (a free Cloudflare tunnel, nothing to set up on the router)"));
    crate::theme::tick(ui, &mut c.look_first, tr("Those who join only look on until I let them edit"));
    ui.horizontal(|ui| {
        ui.label(tr("Port"));
        ui.add(egui::DragValue::new(&mut c.port).range(1024..=65535));
    });
    // (no password: only when chosen here and confirmed, never on the internet; a password
    // typed takes it back)
    if !c.password.is_empty() || c.internet {
        c.no_password = false;
        c.asking_no_password = false;
    }
    if c.internet && c.password.chars().count() < MIN_PASSWORD {
        ui.colored_label(pal().warn, format!("{} {MIN_PASSWORD}", tr("Over the internet the password must have at least this many letters:")));
    } else if c.password.is_empty() && c.no_password {
        ui.colored_label(pal().warn, tr("No password: anybody who reaches this computer's port can join and change the whole map."));
        if ui.small_button(icons::labelled(Icon::Lock, tr("Ask for a password after all"))).clicked() {
            c.no_password = false;
        }
    } else if c.password.is_empty() && c.asking_no_password {
        ui.colored_label(pal().warn, tr("Host without a password? Anybody on this network who finds the port can join and change the whole map."));
        ui.horizontal(|ui| {
            if ui.button(icons::labelled(Icon::Unlock, tr("Yes, without a password"))).clicked() {
                c.no_password = true;
                c.asking_no_password = false;
            }
            if ui.button(tr("No")).clicked() {
                c.asking_no_password = false;
            }
        });
    } else if c.password.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(tr("Type a password the others will need.")).small().color(pal().text_dim));
            if ui.small_button(icons::labelled(Icon::Unlock, tr("Host without a password…"))).clicked() {
                c.asking_no_password = true;
            }
        });
    }
    let password_ok = if c.internet { c.password.chars().count() >= MIN_PASSWORD } else { !c.password.is_empty() || c.no_password };
    let can_host = ed.doc.is_some() && !c.name.trim().is_empty() && (c.lan || c.internet) && password_ok;
    if ui.add_enabled(can_host, egui::Button::new(icons::labelled(Icon::Public, tr("Host")))).on_disabled_hover_text(tr("Open a map, type a name and a password first")).clicked() {
        c.host(ed);
    }
    ui.separator();
    ui.heading(tr("Join a map"));
    ui.add(egui::TextEdit::singleline(&mut c.address).hint_text("192.168.0.10:27560  /  https://….trycloudflare.com").desired_width(f32::INFINITY));
    let unsaved = ed.doc.as_ref().map(|d| d.is_dirty()).unwrap_or(false);
    if unsaved {
        ui.colored_label(pal().warn, tr("The map open now has unsaved changes: joining closes it. Save it first."));
    }
    let can_join = !c.address.trim().is_empty() && !c.name.trim().is_empty() && !unsaved;
    if ui.add_enabled(can_join, egui::Button::new(icons::labelled(Icon::Login, trc("a multiplayer session", "Join")))).clicked() {
        c.join();
    }
}

fn live(ui: &mut egui::Ui, c: &mut Collab, ed: &mut Editor) {
    let settled = c.settled() && !ed.history.is_open();
    let mut leave = false;
    let (mut role, mut asked, mut go) = (None, None, None);
    {
        let Some(l) = c.live() else { return };
        ui.label(RichText::new(&l.map.name).strong());
        match &l.hosting {
            Some(h) => {
                ui.label(tr("You host this map. Give the others one of these:"));
                for (a, what) in &h.addrs {
                    copy_row(ui, a, what);
                }
                if !h.addrs.is_empty() {
                    ui.label(RichText::new(tr("On this network the connection is not encrypted: somebody listening in can see the map, and from what they catch try passwords on their own computer. Use a long password, or the internet tunnel (encrypted).")).small().color(pal().warn));
                }
                ui.label(RichText::new(tr("Those who edit can change the whole map. Beside each name you say who edits and who only looks on.")).small().color(pal().text_dim));
                match &*h.tunnel.lock().unwrap_or_else(|e| e.into_inner()) {
                    TunnelState::Off => {}
                    TunnelState::Starting => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(tr("Opening the Cloudflare tunnel… (fetched the first time)"));
                        });
                    }
                    t @ TunnelState::Up(_) => match t.url() {
                        Some(u) => copy_row(ui, &u, tr("internet")),
                        None => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(tr("Waiting for Cloudflare's address…"));
                            });
                        }
                    },
                    TunnelState::Failed => {
                        ui.colored_label(pal().warn, tr("The Cloudflare tunnel could not be opened (no cloudflared, or no internet). The LAN addresses still work."));
                    }
                }
            }
            None => {
                ui.label(tr("You joined this map. The host saves it."));
            }
        }
        if l.getting_back() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.colored_label(pal().warn, tr("The connection broke: joining again…"));
            });
        }
        ui.label(RichText::new(if settled { tr("Everything of yours is with the others") } else { tr("Sending your edits…") }).small().color(pal().text_dim));
        ui.separator();
        ui.label(format!("{} ({})", tr("In the session"), l.peers.len()));
        for p in &l.peers {
            ui.horizontal_wrapped(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 5.0, Color32::from_rgb(p.color[0], p.color[1], p.color[2]));
                // (names and chat are shown as plain text)
                let mut t = RichText::new(&p.name);
                if p.id == l.you.id {
                    t = t.strong();
                }
                ui.label(t);
                let says = |r: Role| match r {
                    Role::Host => tr("host"),
                    Role::Editor => tr("edits"),
                    Role::Viewer => tr("looks on"),
                };
                if l.hosting.is_some() && p.role != Role::Host {
                    egui::ComboBox::from_id_salt(("role", p.id)).selected_text(says(p.role)).width(90.0).show_ui(ui, |ui| {
                        for r in [Role::Editor, Role::Viewer] {
                            if ui.selectable_label(p.role == r, says(r)).clicked() && p.role != r {
                                role = Some((p.id, r));
                            }
                        }
                    });
                } else {
                    ui.label(RichText::new(says(p.role)).small().color(pal().text_dim));
                }
                if p.id != l.you.id {
                    let at = l.seen.get(&p.id).and_then(|(s, _)| s.cursor);
                    if ui.add_enabled_ui(at.is_some(), |ui| icons::small(ui, Icon::Search, tr("Look at where they work"))).inner.clicked() {
                        go = at;
                    }
                    if let Some((s, _)) = l.seen.get(&p.id) {
                        ui.label(RichText::new(&s.tool).small().color(pal().text_dim));
                    }
                    if l.hosting.is_some() && icons::small(ui, Icon::Close, tr("Take out of the session…")).clicked() {
                        asked = Some(p.id);
                    }
                }
            });
        }
        if !l.missing.is_empty() {
            egui::CollapsingHeader::new(RichText::new(format!("{} ({})", tr("Not installed here, so not seen"), l.missing.len())).color(pal().warn)).id_salt("collab missing").show(ui, |ui| {
                ui.label(RichText::new(tr("The map keeps them, and the others see them. Install the mods they belong to and join again.")).small().color(pal().text_dim));
                if ui.button(icons::labelled(Icon::Copy, tr("Copy the list"))).clicked() {
                    ui.ctx().copy_text(l.missing.join("\n"));
                }
                egui::ScrollArea::vertical().id_salt("collab missing list").max_height(140.0).show_rows(ui, ui.text_style_height(&egui::TextStyle::Small), l.missing.len(), |ui, rows| {
                    for f in &l.missing[rows] {
                        ui.label(RichText::new(f).small());
                    }
                });
            });
        }
        ui.separator();
        egui::ScrollArea::vertical().max_height(140.0).stick_to_bottom(true).show(ui, |ui| {
            for (who, text) in &l.chat {
                let p = l.peers.iter().find(|p| p.id == *who);
                let color = p.map(|p| Color32::from_rgb(p.color[0], p.color[1], p.color[2])).unwrap_or(pal().text_dim);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(p.map(|p| p.name.as_str()).unwrap_or("?")).color(color).strong());
                    ui.label(text);
                });
            }
        });
    }
    if let Some((id, r)) = role {
        c.set_role(id, r);
    }
    if let Some([x, y, z]) = go {
        c.go_to = Some(glam::DVec3::new(x, y, z));
    }
    if asked.is_some() {
        c.removing = asked;
    }
    let who = c.removing.and_then(|id| c.live()?.peers.iter().find(|p| p.id == id).map(|p| (id, p.name.clone())));
    if let Some((id, name)) = who {
        ui.group(|ui| {
            ui.label(format!("{} {name}?", tr("Take out of the session:")));
            ui.label(RichText::new(tr("That name cannot join again. A new password keeps them from coming back under another one (optional).")).small().color(pal().text_dim));
            ui.add(egui::TextEdit::singleline(&mut c.new_password).password(true).hint_text(tr("New password")).desired_width(200.0));
            // (as when hosting: over the internet a short one is no protection)
            let short = c.internet && !c.new_password.is_empty() && c.new_password.chars().count() < MIN_PASSWORD;
            if short {
                ui.colored_label(pal().warn, format!("{} {MIN_PASSWORD}", tr("Over the internet the password must have at least this many letters:")));
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(!short, egui::Button::new(tr("Take out"))).clicked() {
                    c.remove(id);
                }
                if ui.button(tr("Cancel")).clicked() {
                    c.removing = None;
                    c.new_password.clear();
                }
            });
        });
    } else {
        c.removing = None;
    }
    let r = ui.add(egui::TextEdit::singleline(&mut c.say).char_limit(500).hint_text(tr("Say something…")).desired_width(f32::INFINITY));
    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        c.say();
        r.request_focus();
    }
    ui.separator();
    if ui.button(icons::labelled(Icon::Logout, tr("Leave"))).clicked() {
        leave = true;
    }
    if leave {
        c.leave(ed);
    }
}

fn copy_row(ui: &mut egui::Ui, text: &str, what: &str) {
    ui.horizontal(|ui| {
        ui.monospace(text);
        ui.label(RichText::new(what).small().color(pal().text_dim));
        if icons::small(ui, Icon::Copy, tr("Copy")).clicked() {
            ui.ctx().copy_text(text.to_string());
        }
    });
}
